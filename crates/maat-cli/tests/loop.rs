#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::Command;

struct Repo {
    dir: tempfile::TempDir,
}

fn example() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/layered-app")
}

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

impl Repo {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        copy_dir(&example(), dir.path());
        let repo = Self { dir };
        repo.git(&["init", "-q", "-b", "main"]);
        repo.commit("init");
        repo
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn git(&self, args: &[&str]) {
        let status = Command::new("git")
            .args([
                "-c",
                "user.name=maat",
                "-c",
                "user.email=maat@example.com",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .current_dir(self.root())
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }

    fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    fn write(&self, rel: &str, text: &str) {
        std::fs::write(self.root().join(rel), text).unwrap();
    }

    fn maat(&self, args: &[&str]) -> (i32, String, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_maat"))
            .args(args)
            .current_dir(self.root())
            .output()
            .unwrap();
        (
            out.status.code().unwrap(),
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    }

    fn json(&self, args: &[&str]) -> (i32, serde_json::Value) {
        let mut full = args.to_vec();
        full.extend(["--format", "json"]);
        let (code, out, err) = self.maat(&full);
        let value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out} {err}"));
        (code, value)
    }
}

const FIXED_DOMAIN: &str = "export interface Order {\n  id: string;\n  total: number;\n}\n\nexport interface OrderRepository {\n  save(order: Order): void;\n}\n\nexport function confirm(order: Order): Order {\n  return order;\n}\n";
const FIXED_APPLICATION: &str = "import { confirm, type Order, type OrderRepository } from \"../domain/order\";\n\nexport function placeOrder(orders: OrderRepository, order: Order): Order {\n  orders.save(order);\n  return confirm(order);\n}\n";
const FIXED_INFRASTRUCTURE: &str = "import type { Order, OrderRepository } from \"../domain/order\";\n\nconst saved: Order[] = [];\n\nexport const orderRepository: OrderRepository = {\n  save(order) {\n    saved.push(order);\n  },\n};\n";

fn fix(repo: &Repo) {
    repo.write("src/domain/order.ts", FIXED_DOMAIN);
    repo.write("src/application/place-order.ts", FIXED_APPLICATION);
    repo.write(
        "src/infrastructure/order-repository.ts",
        FIXED_INFRASTRUCTURE,
    );
}

#[test]
fn violation_blocks_then_fix_allows() {
    let repo = Repo::new();

    let (code, out, _) = repo.maat(&["gate", "evaluate", "merge"]);
    assert_eq!(code, 11, "no evidence yet: {out}");

    let (code, report) = repo.json(&["check"]);
    assert_eq!(code, 10);
    let result = &report["results"][0];
    assert_eq!(result["evidence"]["outcome"], "failed");
    assert_eq!(
        result["defined_by"]["source"],
        ".maat/policies/organization.toml"
    );
    let diagnostic = &result["evidence"]["diagnostics"][0];
    assert_eq!(diagnostic["location"]["path"], "src/domain/order.ts");
    assert_eq!(diagnostic["location"]["start"]["line"], 1);
    assert!(
        diagnostic["help"]
            .as_str()
            .unwrap()
            .contains("may depend on")
    );
    assert_eq!(
        result["evidence"]["reproduce"]["command"],
        serde_json::json!(["maat", "check", "--rule", "architecture.layers"])
    );

    let (code, gate) = repo.json(&["gate", "evaluate", "merge"]);
    assert_eq!(
        (code, gate["decision"]["verdict"].as_str()),
        (10, Some("block"))
    );
    assert_eq!(gate["findings"][0]["rule"], "architecture.layers");
    let (_, human, _) = repo.maat(&["gate", "evaluate", "merge"]);
    assert!(human.contains("src/domain/order.ts:1:27"), "{human}");

    fix(&repo);
    let (code, _, _) = repo.maat(&["gate", "evaluate", "merge"]);
    assert_eq!(
        code, 11,
        "evidence for the old commit must not count for the fixed working tree"
    );

    let (code, out, _) = repo.maat(&["check"]);
    assert_eq!(code, 0, "{out}");
    let (code, out, _) = repo.maat(&["gate", "evaluate", "merge"]);
    assert_eq!(code, 0, "{out}");

    repo.commit("fix layering");
    let (code, _, _) = repo.maat(&["gate", "evaluate", "merge"]);
    assert_eq!(code, 11, "a new commit needs its own evidence");
    let (code, _, _) = repo.maat(&["hook", "run", "merge.before"]);
    assert_eq!(code, 0);
    let (code, gate) = repo.json(&["gate", "evaluate", "merge"]);
    assert_eq!(code, 0);
    assert_eq!(gate["decision"]["subject"]["kind"], "git_commit");
}

#[test]
fn repository_cannot_lower_a_locked_rule() {
    let repo = Repo::new();
    repo.write(
        ".maat/maat.toml",
        "version = 1\nextends = [\"policies/organization.toml\"]\n\n[rules.\"architecture.layers\"]\nrequirement = \"recommended\"\n",
    );
    let (code, _, err) = repo.maat(&["check"]);
    assert_eq!(code, 1);
    assert!(
        err.contains("is locked by .maat/policies/organization.toml"),
        "{err}"
    );
}

#[test]
fn weakening_the_organization_policy_requires_approval() {
    let repo = Repo::new();
    fix(&repo);
    repo.commit("fix");
    repo.git(&["checkout", "-q", "-b", "agent"]);
    let policy =
        std::fs::read_to_string(repo.root().join(".maat/policies/organization.toml")).unwrap();
    repo.write(
        ".maat/policies/organization.toml",
        &policy.replace(
            "require = [\"architecture.layers\", \"features.anchors\"]",
            "require = [\"features.anchors\"]",
        ),
    );
    repo.commit("relax gate");

    let (code, out, _) = repo.maat(&["policy", "diff", "--base", "main"]);
    assert_eq!(code, 12);
    assert!(
        out.contains("gate `merge` no longer requires `architecture.layers`"),
        "{out}"
    );

    let (code, gate) = repo.json(&["gate", "evaluate", "merge", "--base", "main"]);
    assert_eq!(
        (code, gate["decision"]["verdict"].as_str()),
        (12, Some("require_approval"))
    );

    let (code, _, _) = repo.maat(&[
        "gate",
        "evaluate",
        "merge",
        "--base",
        "main",
        "--policy-changes-approved",
        "--fresh",
    ]);
    assert_eq!(code, 0);
}

#[test]
fn a_broken_plugin_never_passes() {
    let repo = Repo::new();
    fix(&repo);
    let policy =
        std::fs::read_to_string(repo.root().join(".maat/policies/organization.toml")).unwrap();
    repo.write(
        ".maat/policies/organization.toml",
        &policy.replace(
            "command = [\"maat\", \"plugin\", \"exec\", \"architecture\"]",
            "command = [\"definitely-not-a-real-plugin\"]",
        ),
    );
    let (code, report) = repo.json(&["check"]);
    assert_eq!(code, 11);
    assert_eq!(report["results"][0]["evidence"]["outcome"], "error");
    let (code, _, _) = repo.maat(&["gate", "evaluate", "merge"]);
    assert_eq!(code, 11);
}

#[test]
fn forged_evidence_is_rejected_and_fresh_gates_ignore_the_store() {
    let repo = Repo::new();
    let (_, report) = repo.json(&["check"]);
    let stored = repo
        .root()
        .join(report["results"][0]["stored_at"].as_str().unwrap());
    let mut forged: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&stored).unwrap()).unwrap();
    std::fs::remove_file(&stored).unwrap();
    forged["outcome"] = serde_json::json!("passed");
    forged["diagnostics"] = serde_json::json!([]);
    repo.write(".maat/evidence/forged.json", &forged.to_string());

    let (code, gate) = repo.json(&["gate", "evaluate", "merge"]);
    assert_eq!(code, 11, "{gate}");
    assert!(
        gate["rejected_evidence_files"][0]
            .as_str()
            .unwrap()
            .contains("does not match its id")
    );

    let (code, gate) = repo.json(&["gate", "evaluate", "merge", "--fresh"]);
    assert_eq!((code, gate["fresh"].as_bool()), (10, Some(true)), "{gate}");
}

#[test]
fn init_creates_a_working_configuration() {
    let dir = tempfile::tempdir().unwrap();
    let status = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(status.success());
    let maat = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_maat"))
            .args(args)
            .current_dir(dir.path())
            .output()
            .unwrap()
    };
    assert!(maat(&["init"]).status.success());
    assert_eq!(maat(&["init"]).status.code(), Some(1));
    let ignore = std::fs::read_to_string(dir.path().join(".gitignore")).unwrap();
    assert!(ignore.contains("/.maat/evidence/"));
    let out = maat(&["check"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

#[test]
fn sarif_output_conforms_to_the_official_schema() {
    let repo = Repo::new();
    let (code, out, err) = repo.maat(&["check", "--format", "sarif"]);
    assert_eq!(code, 10, "{err}");
    let sarif: serde_json::Value = serde_json::from_str(&out).unwrap();
    let schema_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sarif-schema-2.1.0.json");
    let schema: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(schema_path).unwrap()).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let errors: Vec<String> = validator
        .iter_errors(&sarif)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let mut broken = sarif.clone();
    broken.as_object_mut().unwrap().remove("version");
    assert!(
        !validator.is_valid(&broken),
        "the validator must reject SARIF without a version"
    );

    let result = &sarif["runs"][0]["results"][0];
    assert_eq!(result["ruleId"], "architecture.layers");
    assert_eq!(result["level"], "error");
    let location = &result["locations"][0]["physicalLocation"];
    assert_eq!(location["artifactLocation"]["uri"], "src/domain/order.ts");
    assert_eq!(location["region"]["startLine"], 1);
    assert_eq!(
        sarif["runs"][0]["invocations"][0]["executionSuccessful"],
        true
    );

    let (code, _, err) = repo.maat(&["policy", "resolve", "--format", "sarif"]);
    assert_eq!(code, 1);
    assert!(err.contains("only supported by `check`"), "{err}");
}

#[test]
fn explain_tells_an_agent_why_a_rule_applies() {
    let repo = Repo::new();
    let (code, before) = repo.json(&["explain", "architecture.layers"]);
    assert_eq!(code, 0);
    assert_eq!(
        before["rule"]["defined_by"]["source"],
        ".maat/policies/organization.toml"
    );
    assert_eq!(before["rule"]["locked"], true);
    assert_eq!(before["gates"], serde_json::json!(["merge"]));
    assert_eq!(
        before["hooks"],
        serde_json::json!(["commit.before", "merge.before"])
    );
    assert!(before.get("latest").is_none());

    repo.maat(&["check"]);
    let (_, after) = repo.json(&["explain", "architecture.layers"]);
    assert_eq!(after["latest"]["outcome"], "failed");

    let (code, out, _) = repo.maat(&["explain", "architecture.layers"]);
    assert_eq!(code, 0);
    assert!(out.contains("required by gates: merge"), "{out}");
    assert!(out.contains("latest result for this code: FAIL"), "{out}");

    let (code, _, err) = repo.maat(&["explain", "no.such-rule"]);
    assert_eq!(code, 1);
    assert!(err.contains("unknown rule"), "{err}");
}

fn feature_status(repo: &Repo) -> String {
    let (code, map) = repo.json(&["feature", "list"]);
    assert_eq!(code, 0, "{map}");
    map["features"][0]["status"].as_str().unwrap().to_owned()
}

#[test]
fn feature_status_follows_anchors_and_evidence() {
    let repo = Repo::new();
    assert_eq!(feature_status(&repo), "unverified");

    let (code, _, _) = repo.maat(&["check"]);
    assert_eq!(code, 10);
    assert_eq!(feature_status(&repo), "failing");

    fix(&repo);
    let (code, out, _) = repo.maat(&["check"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(feature_status(&repo), "verified");

    let (code, feature) = repo.json(&["feature", "inspect", "orders.place"]);
    assert_eq!(code, 0);
    assert_eq!(feature["feature"]["owner"], "team-orders");
    assert_eq!(feature["rules"][0]["outcome"], "passed");

    std::fs::remove_file(repo.root().join("tests/place-order.test.ts")).unwrap();
    assert_eq!(feature_status(&repo), "broken");
    let (code, report) = repo.json(&["check"]);
    assert_eq!(code, 10);
    let features = report["results"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["evidence"]["rule"] == "features.anchors")
        .unwrap();
    assert_eq!(features["evidence"]["outcome"], "failed");
    let (code, out, _) = repo.maat(&["gate", "evaluate", "merge"]);
    assert_eq!(code, 10, "{out}");

    let (code, _, err) = repo.maat(&["feature", "inspect", "no.such-feature"]);
    assert_eq!(code, 1);
    assert!(err.contains("unknown feature"), "{err}");
}

struct Server(std::process::Child, u16);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn serve(repo: &Repo) -> Server {
    serve_with(repo, &[])
}

fn serve_with(repo: &Repo, extra: &[&str]) -> Server {
    use std::io::BufRead;
    let mut child = Command::new(env!("CARGO_BIN_EXE_maat"))
        .args(["ui", "--port", "0"])
        .args(extra)
        .current_dir(repo.root())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    std::io::BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let url = line
        .split_whitespace()
        .find(|w| w.starts_with("http://"))
        .unwrap();
    let port = url.rsplit(':').next().unwrap().parse().unwrap();
    Server(child, port)
}

fn http(port: u16, method: &str, path: &str, host: &str) -> (u16, String) {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
    )
    .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    let status = response.split(' ').nth(1).unwrap().parse().unwrap();
    let body = response
        .split_once("\r\n\r\n")
        .map_or_else(String::new, |(_, b)| b.to_owned());
    (status, body)
}

#[test]
fn ui_server_is_local_read_only_and_serves_the_api() {
    let repo = Repo::new();
    repo.maat(&["check"]);
    let server = serve(&repo);
    let host = format!("127.0.0.1:{}", server.1);

    let (status, body) = http(server.1, "GET", "/api/feature-map", &host);
    assert_eq!(status, 200, "{body}");
    let map: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(map["features"][0]["feature"]["id"], "orders.place");
    assert_eq!(map["features"][0]["status"], "failing");

    let (status, body) = http(
        server.1,
        "GET",
        "/api/gates/merge",
        &format!("localhost:{}", server.1),
    );
    assert_eq!(status, 200, "{body}");
    let gate: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(gate["decision"]["verdict"], "block");

    let (status, body) = http(server.1, "GET", "/", &host);
    assert_eq!(status, 200);
    assert!(
        body.contains("<html") || body.contains("<!doctype html"),
        "{body}"
    );

    assert_eq!(
        http(server.1, "GET", "/api/feature-map", "evil.example:80").0,
        403
    );
    assert_eq!(http(server.1, "POST", "/api/feature-map", &host).0, 405);
    let (status, body) = http(
        server.1,
        "GET",
        "/api/machine?path=machines%2Forder.json",
        &host,
    );
    assert_eq!(status, 200, "{body}");
    let machine: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(machine["report"]["machine"], "order");
    assert!(
        machine["test_paths"].as_array().unwrap().len()
            >= machine["report"]["edges"].as_array().unwrap().len()
    );
    assert_eq!(
        http(
            server.1,
            "GET",
            "/api/machine?path=..%2F..%2Fetc%2Fpasswd",
            &host
        )
        .0,
        400
    );
    assert_eq!(
        http(
            server.1,
            "GET",
            "/api/machine?path=machines%2Fnope.json",
            &host
        )
        .0,
        404
    );
    assert_eq!(http(server.1, "GET", "/api/machine", &host).0, 400);
    assert_eq!(http(server.1, "GET", "/api/nope", &host).0, 404);
    assert_eq!(http(server.1, "GET", "/api/gates/nope", &host).0, 404);
    assert_eq!(
        http(server.1, "GET", "/api/gates/Not%20An%20Id", &host).0,
        400
    );
}

#[test]
fn a_shortcut_that_skips_payment_is_caught_with_a_counterexample() {
    let repo = Repo::new();
    let (code, report) = repo.json(&["check", "--rule", "machines.order"]);
    assert_eq!(code, 0, "{report}");

    let machine = std::fs::read_to_string(repo.root().join("machines/order.json")).unwrap();
    repo.write(
        "machines/order.json",
        &machine.replace(
            "\"CHECKOUT\": \"payment\"",
            "\"CHECKOUT\": \"payment\", \"EXPRESS\": \"shipped\"",
        ),
    );
    let (code, report) = repo.json(&["check", "--rule", "machines.order"]);
    assert_eq!(code, 10);
    let evidence = &report["results"][0]["evidence"];
    assert_eq!(evidence["assurance"], "static_analysis");
    assert!(
        evidence["scope"]["assumptions"][0]
            .as_str()
            .unwrap()
            .contains("guards")
    );
    let message = evidence["diagnostics"][0]["message"].as_str().unwrap();
    assert!(
        message.contains("without passing through `paid`") && message.contains("EXPRESS"),
        "{message}"
    );

    let (code, out, _) = repo.maat(&["machine", "inspect", "machines/order.json"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("cart --EXPRESS--> shipped"), "{out}");
    let (code, paths) = repo.json(&["machine", "paths", "machines/order.json"]);
    assert_eq!(code, 0);
    assert!(
        paths
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["covers"]["event"] == "EXPRESS")
    );
}

const RECORDER: &str = r#"import { appendFileSync, readFileSync } from "node:fs";
appendFileSync(process.argv[2], readFileSync(0, "utf8") + "\n");
"#;

#[test]
fn the_outer_loop_dispatches_escalates_and_closes_only_when_fixed() {
    let repo = Repo::new();
    let tools = tempfile::tempdir().unwrap();
    std::fs::write(tools.path().join("record.mjs"), RECORDER).unwrap();
    let path = |name: &str| tools.path().join(name).to_string_lossy().replace('\\', "/");
    let config = std::fs::read_to_string(repo.root().join(".maat/maat.toml")).unwrap();
    repo.write(
        ".maat/maat.toml",
        &format!(
            "{config}\n[routines.nightly]\nrules = [\"architecture.layers\"]\nmax_attempts = 2\ncooldown_minutes = 0\ndispatch = [\"node\", \"{}\", \"{}\"]\nescalate = [\"node\", \"{}\", \"{}\"]\n",
            path("record.mjs"),
            path("dispatched.jsonl"),
            path("record.mjs"),
            path("escalated.jsonl")
        ),
    );
    repo.commit("add routine");
    let lines = |name: &str| -> Vec<serde_json::Value> {
        std::fs::read_to_string(tools.path().join(name))
            .unwrap_or_default()
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    };

    let (code, report) = repo.json(&["routine", "run", "nightly"]);
    assert_eq!(code, 10);
    assert_eq!(report["changes"]["opened"].as_array().unwrap().len(), 1);
    assert!(
        lines("dispatched.jsonl").is_empty(),
        "without --dispatch nothing is sent"
    );

    repo.json(&["routine", "run", "nightly", "--dispatch"]);
    repo.json(&["routine", "run", "nightly", "--dispatch"]);
    let tasks = lines("dispatched.jsonl");
    assert_eq!(tasks.len(), 2);
    assert!(
        tasks[0]["branch"]
            .as_str()
            .unwrap()
            .starts_with("maat/fix-")
    );
    assert_eq!(
        tasks[0]["verify"],
        serde_json::json!(["maat", "gate", "evaluate", "merge", "--fresh"])
    );
    assert_eq!(tasks[0]["finding"]["rule"], "architecture.layers");

    let (_, report) = repo.json(&["routine", "run", "nightly", "--dispatch"]);
    assert_eq!(report["escalated"], 1);
    let escalated = lines("escalated.jsonl");
    assert_eq!(escalated.len(), 1);
    assert!(
        escalated[0]["instructions"][0]
            .as_str()
            .unwrap()
            .contains("Escalated to a person")
    );
    let (_, findings) = repo.json(&["findings", "--status", "all"]);
    assert_eq!(findings[0]["status"], "escalated");
    assert_eq!(findings[0]["attempts"].as_array().unwrap().len(), 2);

    fix(&repo);
    repo.commit("fix layering");
    let (code, report) = repo.json(&["routine", "run", "nightly", "--dispatch"]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["changes"]["fixed"].as_array().unwrap().len(), 1);
    let (_, findings) = repo.json(&["findings", "--status", "fixed"]);
    assert_eq!(findings[0]["status"], "fixed");
    let sent = lines("dispatched.jsonl");
    assert_eq!(
        sent.len(),
        3,
        "the dispatcher is told once that the finding was resolved"
    );
    assert_eq!(sent[2]["action"]["action"], "resolved");
    repo.json(&["routine", "run", "nightly", "--dispatch"]);
    assert_eq!(
        lines("dispatched.jsonl").len(),
        3,
        "fixed findings are never dispatched again"
    );
}

#[test]
fn unchanged_code_is_not_verified_twice() {
    let repo = Repo::new();
    let config = std::fs::read_to_string(repo.root().join(".maat/maat.toml")).unwrap();
    repo.write(
        ".maat/maat.toml",
        &format!("{config}\n[routines.nightly]\nrules = [\"architecture.layers\"]\n"),
    );
    repo.commit("add routine");

    let (_, first) = repo.json(&["routine", "run", "nightly", "--skip-if-unchanged"]);
    assert_eq!(first["skipped"], false);
    assert_eq!(first["check"]["results"].as_array().unwrap().len(), 1);
    let (code, second) = repo.json(&["routine", "run", "nightly", "--skip-if-unchanged"]);
    assert_eq!(second["skipped"], true);
    assert_eq!(second["check"]["results"].as_array().unwrap().len(), 0);
    assert_eq!(code, 10, "skipping does not hide open findings");
    assert_eq!(second["open"], 1);

    fix(&repo);
    repo.commit("fix");
    let (code, third) = repo.json(&["routine", "run", "nightly", "--skip-if-unchanged"]);
    assert_eq!(third["skipped"], false);
    assert_eq!(code, 0);
}

const ORDER_TEST: &str = "import { placeOrder } from \"../src/application/place-order\";\n\ntest(\"places an order\", () => {\n  expect(placeOrder).toBeDefined();\n  expect(typeof placeOrder).toBe(\"function\");\n});\n";

fn verdict(repo: &Repo, extra: &[&str]) -> (i32, serde_json::Value) {
    let mut args = vec!["gate", "evaluate", "merge", "--base", "main", "--fresh"];
    args.extend(extra);
    repo.json(&args)
}

#[test]
fn weakening_tests_or_the_specification_requires_approval() {
    let repo = Repo::new();
    fix(&repo);
    repo.write("tests/place-order.test.ts", ORDER_TEST);
    repo.commit("tested");
    repo.git(&["checkout", "-q", "-b", "agent"]);

    repo.write(
        "tests/extra.test.ts",
        "test(\"more\", () => {\n  expect(1).toBe(1);\n});\n",
    );
    let (code, gate) = verdict(&repo, &[]);
    assert_eq!(code, 0, "adding tests needs no approval: {gate:#}");

    repo.write(
        "tests/place-order.test.ts",
        &ORDER_TEST.replace("  expect(typeof placeOrder).toBe(\"function\");\n", ""),
    );
    let (code, gate) = verdict(&repo, &[]);
    assert_eq!(
        (code, gate["decision"]["verdict"].as_str()),
        (12, Some("require_approval")),
        "{gate:#}"
    );
    assert_eq!(gate["protected_changes"][0]["kind"], "assertions_removed");
    let (_, out, _) = repo.maat(&["gate", "evaluate", "merge", "--base", "main"]);
    assert!(out.contains("verification change needs approval"), "{out}");

    let (code, _) = verdict(&repo, &["--policy-changes-approved"]);
    assert_eq!(code, 12, "a policy approval does not cover tests");
    let (code, gate) = verdict(&repo, &["--verification-changes-approved"]);
    assert_eq!(code, 0, "{gate:#}");

    repo.write(
        "tests/place-order.test.ts",
        &ORDER_TEST.replace("test(", "test.skip("),
    );
    let (_, gate) = verdict(&repo, &[]);
    assert_eq!(gate["protected_changes"][0]["kind"], "skip_added");

    repo.write(
        "tests/place-order.test.ts",
        &ORDER_TEST.replace(".toBe(\"function\")", ".toBe(\"object\")"),
    );
    let (code, gate) = verdict(&repo, &[]);
    assert_eq!(code, 12, "{gate:#}");
    let change = &gate["protected_changes"][0];
    assert_eq!(change["kind"], "expected_changed", "{gate:#}");
    assert_eq!(change["before"], serde_json::json!(["\"function\""]));
    assert_eq!(change["after"], serde_json::json!(["\"object\""]));
    let (code, _) = verdict(&repo, &["--verification-changes-approved"]);
    assert_eq!(code, 0);

    repo.write(
        "tests/place-order.test.ts",
        &ORDER_TEST.replace(
            "  expect(typeof placeOrder).toBe(\"function\");\n",
            "  expect(\n    typeof placeOrder,\n  ).toBe(\"function\");\n",
        ),
    );
    let (code, gate) = verdict(&repo, &[]);
    assert_eq!(code, 0, "reformatting keeps the expected values: {gate:#}");
    repo.write(
        "tests/place-order.test.ts",
        &ORDER_TEST.replace(
            "  expect(typeof placeOrder).toBe(\"function\");\n",
            "  expect(\n    typeof placeOrder,\n  ).toBe(\n    \"string\",\n  );\n",
        ),
    );
    let (code, gate) = verdict(&repo, &[]);
    assert_eq!(code, 12, "{gate:#}");
    assert_eq!(gate["protected_changes"][0]["kind"], "expected_changed");

    repo.write("tests/place-order.test.ts", ORDER_TEST);
    let machine = std::fs::read_to_string(repo.root().join("machines/order.json")).unwrap();
    repo.write(
        "machines/order.json",
        &machine.replace("\"cart\"", "\"basket\""),
    );
    let (_, gate) = verdict(&repo, &[]);
    assert_eq!(gate["protected_changes"][0]["kind"], "changed", "{gate:#}");
    repo.write("machines/order.json", &machine);

    let policy =
        std::fs::read_to_string(repo.root().join(".maat/policies/organization.toml")).unwrap();
    let unprotected = policy.split("\n[[protected]]").next().unwrap().to_owned() + "\n";
    repo.write(".maat/policies/organization.toml", &unprotected);
    repo.write(
        "tests/place-order.test.ts",
        &ORDER_TEST.replace("  expect(typeof placeOrder).toBe(\"function\");\n", ""),
    );
    let (code, gate) = verdict(&repo, &[]);
    assert_eq!(code, 12, "{gate:#}");
    assert_eq!(gate["weakenings"][0]["kind"], "protection_relaxed");
    assert_eq!(
        gate["protected_changes"][0]["kind"], "assertions_removed",
        "the base branch's protections still apply"
    );
}

fn run_with(root: &Path, cache: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_maat"))
        .args(args)
        .current_dir(root)
        .env("MAAT_CACHE_DIR", cache)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

fn package_repo(dir: &Path, org: &str) -> String {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("org.toml"), org).unwrap();
    let git = |args: &[&str]| {
        let status = Command::new("git")
            .args([
                "-c",
                "user.name=org",
                "-c",
                "user.email=org@example.com",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .current_dir(dir)
            .status()
            .unwrap();
        assert!(status.success());
    };
    if !dir.join(".git").exists() {
        git(&["init", "-q", "-b", "main"]);
    }
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "policy"]);
    dir.to_string_lossy().into_owned()
}

fn use_package(repo: &Repo, entry: &str) {
    let path = repo.root().join(".maat/maat.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    let local = "extends = [\"policies/organization.toml\"]";
    assert!(text.contains(local) || text.starts_with("version = 1\nextends = ["));
    let rest: String = text
        .lines()
        .filter(|l| !l.starts_with("extends = "))
        .flat_map(|l| [l, "\n"])
        .collect();
    let replaced = rest.replacen("version = 1\n", &format!("version = 1\n{entry}"), 1);
    std::fs::write(&path, replaced).unwrap();
}

#[test]
fn shared_policies_are_pinned_by_commit_and_digest() {
    let repo = Repo::new();
    fix(&repo);
    let org =
        std::fs::read_to_string(repo.root().join(".maat/policies/organization.toml")).unwrap();
    let outside = tempfile::tempdir().unwrap();
    let cache = outside.path().join("cache");
    let source = package_repo(&outside.path().join("policies"), &org);

    let (code, pinned, err) = run_with(
        repo.root(),
        &cache,
        &[
            "policy", "pin", "--git", &source, "--rev", "main", "--path", "org.toml",
        ],
    );
    assert_eq!(code, 0, "{err}");
    assert!(pinned.starts_with("extends = [{ git = "), "{pinned}");
    use_package(&repo, &pinned);
    repo.commit("use the shared policy");

    let (code, out, err) = run_with(repo.root(), &cache, &["policy", "resolve"]);
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains("architecture.layers [mandatory, locked]"),
        "{out}"
    );
    assert!(out.contains("org.toml"), "{out}");

    package_repo(
        &outside.path().join("policies"),
        &org.replace("locked = true\n", ""),
    );
    let cached = std::fs::read_dir(cache.join("packages"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    std::fs::write(&cached, "version = 1\n").unwrap();
    let (code, out, err) = run_with(repo.root(), &cache, &["policy", "resolve"]);
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains("architecture.layers [mandatory, locked]"),
        "the pin ignores new commits and a tampered cache: {out}"
    );

    std::fs::remove_dir_all(outside.path().join("policies")).unwrap();
    std::fs::remove_dir_all(cache.join("git")).unwrap();
    let (code, _, err) = run_with(repo.root(), &cache, &["policy", "resolve"]);
    assert_eq!(code, 0, "a verified cache works offline: {err}");

    let text = std::fs::read_to_string(repo.root().join(".maat/maat.toml")).unwrap();
    let digest = text.split("sha256 = \"").nth(1).unwrap()[..64].to_owned();
    repo.write(".maat/maat.toml", &text.replace(&digest, &"0".repeat(64)));
    let (code, _, err) = run_with(repo.root(), &cache, &["policy", "resolve"]);
    assert_ne!(code, 0);
    assert!(err.contains("policy package"), "{err}");
    let rev = text.split("rev = \"").nth(1).unwrap()[..40].to_owned();
    repo.write(".maat/maat.toml", &text.replace(&rev, "main"));
    let (code, _, err) = run_with(repo.root(), &cache, &["policy", "resolve"]);
    assert_ne!(code, 0);
    assert!(err.contains("40-character commit"), "{err}");
    repo.write(".maat/maat.toml", &text);

    repo.write(
        ".maat/maat.toml",
        &text.replace(
            "[gates.merge]",
            "[rules.\"architecture.layers\"]\nrequirement = \"recommended\"\n\n[gates.merge]",
        ),
    );
    let (code, _, err) = run_with(repo.root(), &cache, &["policy", "resolve"]);
    assert_ne!(code, 0);
    assert!(
        err.contains("locked"),
        "a repository cannot lower a locked rule from a package: {err}"
    );
    repo.write(".maat/maat.toml", &text);
}

#[test]
fn pinning_a_weaker_package_requires_approval() {
    let repo = Repo::new();
    fix(&repo);
    let org =
        std::fs::read_to_string(repo.root().join(".maat/policies/organization.toml")).unwrap();
    let outside = tempfile::tempdir().unwrap();
    let cache = outside.path().join("cache");
    let dir = outside.path().join("policies");
    let source = package_repo(&dir, &org);
    let (_, strict, _) = run_with(
        repo.root(),
        &cache,
        &["policy", "pin", "--git", &source, "--path", "org.toml"],
    );
    use_package(&repo, &strict);
    repo.commit("strict");
    repo.git(&["checkout", "-q", "-b", "agent"]);
    package_repo(
        &dir,
        &org.replace(
            "require = [\"architecture.layers\", \"features.anchors\"]",
            "require = [\"features.anchors\"]",
        ),
    );
    let (_, weak, _) = run_with(
        repo.root(),
        &cache,
        &["policy", "pin", "--git", &source, "--path", "org.toml"],
    );
    assert_ne!(strict, weak);
    use_package(&repo, &weak);
    repo.commit("weaker pin");
    let (code, out, err) = run_with(repo.root(), &cache, &["policy", "diff", "--base", "main"]);
    assert_eq!(code, 12, "{out}{err}");
    assert!(
        out.contains("gate `merge` no longer requires `architecture.layers`"),
        "{out}"
    );
}

fn post(port: u16, path: &str, token: Option<&str>, body: &str) -> (u16, serde_json::Value) {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let token = token.map_or_else(String::new, |t| format!("X-Maat-Token: {t}\r\n"));
    write!(
        stream,
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nContent-Type: application/json\r\n{token}Content-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    let status = response.split(' ').nth(1).unwrap().parse().unwrap();
    let body = response.split_once("\r\n\r\n").map_or("", |(_, b)| b);
    (
        status,
        serde_json::from_str(body).unwrap_or(serde_json::Value::Null),
    )
}

#[test]
fn the_policy_can_be_edited_from_the_ui_only_with_its_session_token() {
    let repo = Repo::new();
    let host = |s: &Server| format!("127.0.0.1:{}", s.1);
    let lower = r#"{"changes":[{"op":"set_requirement","rule":"features.anchors","requirement":"recommended"}]}"#;

    let readonly = serve(&repo);
    let (_, view) = http(readonly.1, "GET", "/api/policy", &host(&readonly));
    let view: serde_json::Value = serde_json::from_str(&view).unwrap();
    assert_eq!(view["editable"], false);
    assert_eq!(
        post(readonly.1, "/api/policy/preview", Some("x"), lower).0,
        403
    );
    drop(readonly);

    let server = serve_with(&repo, &["--edit"]);
    let (_, page) = http(server.1, "GET", "/", &host(&server));
    let token = page.split("name=\"maat-token\" content=\"").nth(1).unwrap()[..64].to_owned();
    let (_, view) = http(server.1, "GET", "/api/policy", &host(&server));
    let view: serde_json::Value = serde_json::from_str(&view).unwrap();
    assert_eq!(view["editable"], true);
    let layers = view["rules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "architecture.layers")
        .unwrap();
    assert_eq!(layers["locked"], true);

    assert_eq!(post(server.1, "/api/policy/preview", None, lower).0, 403);
    assert_eq!(
        post(
            server.1,
            "/api/policy/preview",
            Some(&"0".repeat(64)),
            lower
        )
        .0,
        403
    );

    let (status, preview) = post(server.1, "/api/policy/preview", Some(&token), lower);
    assert_eq!(status, 200, "{preview}");
    assert_eq!(preview["valid"], true);
    assert_eq!(preview["applied"], false);
    assert_eq!(preview["weakenings"][0]["kind"], "requirement_lowered");

    let locked = r#"{"changes":[{"op":"set_requirement","rule":"architecture.layers","requirement":"recommended"}]}"#;
    let (_, refused) = post(server.1, "/api/policy/apply", Some(&token), locked);
    assert_eq!(refused["valid"], false);
    assert!(
        refused["errors"][0].as_str().unwrap().contains("locked"),
        "{refused}"
    );

    let before = std::fs::read_to_string(repo.root().join(".maat/maat.toml")).unwrap();
    let (_, applied) = post(server.1, "/api/policy/apply", Some(&token), lower);
    assert_eq!(applied["applied"], true, "{applied}");
    let after = std::fs::read_to_string(repo.root().join(".maat/maat.toml")).unwrap();
    let added = "[rules.\"features.anchors\"]\nrequirement = \"recommended\"\n\n";
    assert_eq!(
        after.replacen(added, "", 1),
        before,
        "only the change is added: {after}"
    );
    let (_, out, _) = repo.maat(&["policy", "resolve"]);
    assert!(out.contains("features.anchors [recommended]"), "{out}");
    let (code, _, _) = repo.maat(&["policy", "diff", "--base", "main"]);
    assert_eq!(
        code, 12,
        "the edit is still a weakening that needs approval in CI"
    );
}

fn signed(root: &Path, key: Option<&Path>, args: &[&str]) -> (i32, serde_json::Value) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_maat"));
    command
        .args(args)
        .args(["--format", "json"])
        .current_dir(root)
        .env_remove("MAAT_SIGNING_KEY");
    match key {
        Some(path) => command.env("MAAT_SIGNING_KEY_FILE", path),
        None => command.env("MAAT_SIGNING_KEY_FILE", root.join("no-such-key")),
    };
    let out = command.output().unwrap();
    let value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)));
    (out.status.code().unwrap(), value)
}

#[test]
fn stored_evidence_counts_only_when_signed_by_a_trusted_key() {
    let repo = Repo::new();
    fix(&repo);
    let keys = tempfile::tempdir().unwrap();
    let (trusted_key, other_key) = (keys.path().join("ci.key"), keys.path().join("laptop.key"));
    let generate = |path: &Path| {
        let out = Command::new(env!("CARGO_BIN_EXE_maat"))
            .args(["key", "generate", "--out"])
            .arg(path)
            .output()
            .unwrap();
        assert!(out.status.success());
        let text = String::from_utf8(out.stdout).unwrap();
        text.split('"').nth(1).unwrap().to_owned()
    };
    let public = generate(&trusted_key);
    generate(&other_key);
    let policy = std::fs::read_to_string(repo.root().join(".maat/maat.toml")).unwrap();
    repo.write(
        ".maat/maat.toml",
        &format!("{policy}\n[signing]\nrequired = true\ntrusted_keys = [\"{public}\"]\n"),
    );
    repo.commit("require signed evidence");
    let root = repo.root();

    signed(root, None, &["check"]);
    let (code, gate) = signed(root, None, &["gate", "evaluate", "merge"]);
    assert_ne!(code, 0, "unsigned evidence does not count: {gate:#}");
    assert!(
        gate["rejected_evidence_files"][0]
            .as_str()
            .unwrap()
            .contains("not signed")
    );

    std::fs::remove_dir_all(root.join(".maat/evidence")).unwrap();
    signed(root, Some(&other_key), &["check"]);
    let (code, gate) = signed(root, None, &["gate", "evaluate", "merge"]);
    assert_ne!(code, 0);
    assert!(
        gate["rejected_evidence_files"][0]
            .as_str()
            .unwrap()
            .contains("does not trust")
    );

    std::fs::remove_dir_all(root.join(".maat/evidence")).unwrap();
    let (_, report) = signed(root, Some(&trusted_key), &["check"]);
    assert_eq!(
        report["results"][0]["evidence"]["signature"]["key"],
        public.as_str()
    );
    let (code, gate) = signed(root, None, &["gate", "evaluate", "merge"]);
    assert_eq!(
        code, 0,
        "evidence signed by the trusted key is accepted without recomputing: {gate:#}"
    );

    let stored = root.join(report["results"][0]["stored_at"].as_str().unwrap());
    let text = std::fs::read_to_string(&stored).unwrap();
    let sig = report["results"][0]["evidence"]["signature"]["signature"]
        .as_str()
        .unwrap();
    let flipped = format!(
        "{}{}",
        if sig.starts_with('0') { '1' } else { '0' },
        &sig[1..]
    );
    std::fs::write(&stored, text.replace(sig, &flipped)).unwrap();
    let (code, gate) = signed(root, None, &["gate", "evaluate", "merge"]);
    assert_ne!(code, 0, "a forged signature is rejected: {gate:#}");

    let out = Command::new(env!("CARGO_BIN_EXE_maat"))
        .args(["key", "show"])
        .env("MAAT_SIGNING_KEY_FILE", &trusted_key)
        .env_remove("MAAT_SIGNING_KEY")
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), public);
}
