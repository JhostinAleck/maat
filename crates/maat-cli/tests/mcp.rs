#![allow(clippy::unwrap_used, clippy::panic, clippy::needless_pass_by_value)]

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            if entry.file_name() != "evidence" {
                copy_dir(&entry.path(), &target);
            }
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .args([
            "-c",
            "user.name=m",
            "-c",
            "user.email=m@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(dir)
        .status()
        .unwrap()
        .success();
    assert!(ok);
}

struct Agent {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next: i64,
}

impl Agent {
    fn start(dir: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_maat"))
            .arg("mcp")
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Self {
            child,
            stdin,
            stdout,
            next: 1,
        }
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        let mut params = params;
        params["_meta"] = json!({
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientCapabilities": {},
        });
        let id = self.next;
        self.next += 1;
        let line =
            json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string();
        writeln!(self.stdin, "{line}").unwrap();
        let mut reply = String::new();
        self.stdout.read_line(&mut reply).unwrap();
        let reply: Value = serde_json::from_str(&reply).unwrap();
        assert_eq!(reply["id"], id);
        reply
    }

    fn tool(&mut self, name: &str, arguments: Value) -> Value {
        let reply = self.request(
            "tools/call",
            json!({ "name": name, "arguments": arguments }),
        );
        assert_eq!(reply["result"]["isError"], false, "{name}: {reply:#}");
        reply["result"]["structuredContent"].clone()
    }
}

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn an_agent_can_find_fix_and_pass_the_gate_over_mcp() {
    let dir = tempfile::tempdir().unwrap();
    copy_dir(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/layered-app"),
        dir.path(),
    );
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-q", "-m", "init"]);
    let mut agent = Agent::start(dir.path());

    let discover = agent.request("server/discover", json!({}));
    assert!(
        discover["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("maat_gate")
    );

    let touched = agent.tool(
        "maat_features_for_paths",
        json!({ "paths": ["src/domain/order.ts"] }),
    );
    assert_eq!(touched["features"][0]["id"], "orders.place");

    let gate = agent.tool("maat_gate", json!({ "gate": "merge" }));
    assert_eq!(gate["decision"]["verdict"], "block");
    assert_eq!(gate["fresh"], true);
    let finding = &gate["findings"][0]["diagnostics"][0];
    assert_eq!(finding["location"]["path"], "src/domain/order.ts");

    std::fs::write(
        dir.path().join("src/domain/order.ts"),
        "export interface Order {\n  id: string;\n  total: number;\n}\n\nexport interface OrderRepository {\n  save(order: Order): void;\n}\n\nexport function confirm(order: Order): Order {\n  return order;\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("src/application/place-order.ts"),
        "import { confirm, type Order, type OrderRepository } from \"../domain/order\";\n\nexport function placeOrder(orders: OrderRepository, order: Order): Order {\n  orders.save(order);\n  return confirm(order);\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("src/infrastructure/order-repository.ts"),
        "import type { Order, OrderRepository } from \"../domain/order\";\n\nconst saved: Order[] = [];\n\nexport const orderRepository: OrderRepository = {\n  save(order) {\n    saved.push(order);\n  },\n};\n",
    )
    .unwrap();

    let report = agent.tool("maat_check", json!({ "rules": ["architecture.layers"] }));
    assert_eq!(report["results"][0]["evidence"]["outcome"], "passed");
    let gate = agent.tool("maat_gate", json!({ "gate": "merge" }));
    assert_eq!(gate["decision"]["verdict"], "allow", "{gate:#}");

    let reply = agent.request(
        "tools/call",
        json!({ "name": "maat_gate", "arguments": { "gate": "merge", "policy_changes_approved": true } }),
    );
    assert_eq!(
        reply["result"]["isError"], true,
        "approval must not be possible over MCP"
    );
    let reply = agent.request(
        "tools/call",
        json!({ "name": "maat_gate", "arguments": { "gate": "merge", "verification_changes_approved": true } }),
    );
    assert_eq!(
        reply["result"]["isError"], true,
        "approving changes to tests must not be possible over MCP"
    );
}
