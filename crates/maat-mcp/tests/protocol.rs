#![allow(clippy::unwrap_used, clippy::panic, clippy::needless_pass_by_value)]

use std::path::{Path, PathBuf};
use std::process::Command;

use maat_mcp::Server;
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

fn workspace() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy_dir(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/layered-app"),
        dir.path(),
    );
    let git = |args: &[&str]| {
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
            .current_dir(dir.path())
            .status()
            .unwrap()
            .success();
        assert!(ok);
    };
    git(&["init", "-q"]);
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "init"]);
    dir
}

fn schema(version: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("tests/fixtures/mcp-schema-{version}.json"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn conforms(version: &str, definition: &str, value: &Value) {
    let root = schema(version);
    let wrapper = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$ref": format!("#/$defs/{definition}"),
        "$defs": root["$defs"],
    });
    let validator = jsonschema::validator_for(&wrapper).unwrap();
    let errors: Vec<String> = validator
        .iter_errors(value)
        .map(|e| format!("{} at {}", e, e.instance_path()))
        .collect();
    assert!(
        errors.is_empty(),
        "{definition} ({version}) violations: {errors:#?}\n{value:#}"
    );
}

const MODERN: &str = "2026-07-28";

fn meta() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": MODERN,
        "io.modelcontextprotocol/clientCapabilities": {},
        "io.modelcontextprotocol/clientInfo": { "name": "test", "version": "1" },
    })
}

fn modern(server: &mut Server, id: i64, method: &str, mut params: Value) -> Value {
    params["_meta"] = meta();
    server
        .handle(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
        .unwrap()
}

fn legacy(server: &mut Server, id: i64, method: &str, params: Value) -> Value {
    server
        .handle(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
        .unwrap()
}

#[test]
fn modern_discovery_and_tool_listing_conform_to_the_spec() {
    let dir = workspace();
    let mut server = Server::new(dir.path().to_path_buf(), None);

    let discover = modern(&mut server, 1, "server/discover", json!({}));
    conforms(MODERN, "JSONRPCResultResponse", &discover);
    conforms(MODERN, "DiscoverResult", &discover["result"]);
    assert_eq!(discover["result"]["supportedVersions"][0], MODERN);
    assert!(
        discover["result"]["supportedVersions"]
            .as_array()
            .unwrap()
            .contains(&json!("2025-11-25"))
    );

    let list = modern(&mut server, 2, "tools/list", json!({}));
    conforms(MODERN, "ListToolsResult", &list["result"]);
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(
        names, sorted,
        "tools must be listed in a deterministic order"
    );
    assert!(
        !names.iter().any(|n| n.contains("approve")),
        "no tool may approve policy changes"
    );
    for tool in list["result"]["tools"].as_array().unwrap() {
        jsonschema::validator_for(&tool["outputSchema"]).unwrap();
        jsonschema::validator_for(&tool["inputSchema"]).unwrap();
    }
}

#[test]
fn legacy_clients_get_the_initialize_handshake() {
    let dir = workspace();
    let mut server = Server::new(dir.path().to_path_buf(), None);
    let init = legacy(
        &mut server,
        1,
        "initialize",
        json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "old", "version": "1" } }),
    );
    conforms("2025-11-25", "InitializeResult", &init["result"]);
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(
        server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })),
        None
    );
    assert_eq!(
        legacy(&mut server, 2, "ping", json!({}))["result"],
        json!({})
    );
    let list = legacy(&mut server, 3, "tools/list", json!({}));
    conforms("2025-11-25", "ListToolsResult", &list["result"]);
    let call = legacy(
        &mut server,
        4,
        "tools/call",
        json!({ "name": "maat_rules", "arguments": {} }),
    );
    conforms("2025-11-25", "CallToolResult", &call["result"]);
    assert_eq!(call["result"]["isError"], false);

    let unknown = legacy(
        &mut server,
        5,
        "initialize",
        json!({ "protocolVersion": "1999-01-01", "capabilities": {}, "clientInfo": { "name": "x", "version": "1" } }),
    );
    assert_eq!(unknown["result"]["protocolVersion"], "2025-11-25");
}

#[test]
fn version_and_request_errors_follow_json_rpc_and_mcp() {
    let dir = workspace();
    let mut server = Server::new(dir.path().to_path_buf(), None);

    let mut params = json!({});
    params["_meta"] = meta();
    params["_meta"]["io.modelcontextprotocol/protocolVersion"] = json!("1900-01-01");
    let unsupported = server
        .handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": params }))
        .unwrap();
    conforms(MODERN, "UnsupportedProtocolVersionError", &unsupported);
    assert_eq!(unsupported["error"]["data"]["requested"], "1900-01-01");

    let no_version = legacy(&mut server, 2, "tools/list", json!({}));
    assert_eq!(no_version["error"]["code"], -32602);
    conforms(MODERN, "JSONRPCErrorResponse", &no_version);

    let unknown_method = modern(&mut server, 3, "resources/list", json!({}));
    assert_eq!(unknown_method["error"]["code"], -32601);

    let unknown_tool = modern(&mut server, 4, "tools/call", json!({ "name": "nope" }));
    assert_eq!(unknown_tool["error"]["code"], -32602);
    assert!(
        unknown_tool["error"]["message"]
            .as_str()
            .unwrap()
            .contains("Unknown tool")
    );

    assert_eq!(
        server
            .handle_line("{ not json")
            .map(|l| serde_json::from_str::<Value>(&l).unwrap()["error"]["code"].clone()),
        Some(json!(-32700))
    );
    assert_eq!(
        server
            .handle(&json!([1, 2]))
            .map(|r| r["error"]["code"].clone()),
        Some(json!(-32600))
    );
    assert_eq!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 1 } })), None);
}

fn call(server: &mut Server, id: i64, name: &str, arguments: Value) -> Value {
    let response = modern(
        server,
        id,
        "tools/call",
        json!({ "name": name, "arguments": arguments }),
    );
    conforms(MODERN, "CallToolResult", &response["result"]);
    response["result"].clone()
}

fn output_schema(server: &mut Server, name: &str) -> Value {
    let list = modern(server, 99, "tools/list", json!({}));
    list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == name)
        .unwrap()["outputSchema"]
        .clone()
}

#[test]
fn tool_results_match_their_declared_output_schemas() {
    let dir = workspace();
    let mut server = Server::new(dir.path().to_path_buf(), None);
    for (name, arguments) in [
        ("maat_rules", json!({})),
        ("maat_features", json!({})),
        (
            "maat_explain_rule",
            json!({ "rule": "architecture.layers" }),
        ),
        (
            "maat_features_for_paths",
            json!({ "paths": ["src/domain/order.ts"] }),
        ),
        ("maat_machine", json!({ "machine": "machines/order.json" })),
        ("maat_findings", json!({})),
    ] {
        let result = call(&mut server, 1, name, arguments);
        assert_eq!(result["isError"], false, "{name}: {result:#}");
        let validator = jsonschema::validator_for(&output_schema(&mut server, name)).unwrap();
        let errors: Vec<String> = validator
            .iter_errors(&result["structuredContent"])
            .map(|e| e.to_string())
            .collect();
        assert!(errors.is_empty(), "{name}: {errors:#?}");
        let text: Value =
            serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(
            text, result["structuredContent"],
            "{name}: text must mirror structured content"
        );
    }

    let rules = call(&mut server, 2, "maat_rules", json!({}));
    let layers = rules["structuredContent"]["rules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "architecture.layers")
        .unwrap();
    assert_eq!(layers["locked"], true);
    assert_eq!(layers["gates"], json!(["merge"]));

    let touched = call(
        &mut server,
        3,
        "maat_features_for_paths",
        json!({ "paths": ["src/domain/order.ts", "README.md"] }),
    );
    assert_eq!(
        touched["structuredContent"]["features"][0]["id"],
        "orders.place"
    );
}

#[test]
fn bad_arguments_and_engine_failures_are_tool_errors_the_model_can_read() {
    let dir = workspace();
    let mut server = Server::new(dir.path().to_path_buf(), None);
    let bad = call(
        &mut server,
        1,
        "maat_explain_rule",
        json!({ "rule": "architecture.layers", "extra": 1 }),
    );
    assert_eq!(bad["isError"], true);
    assert!(
        bad["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("invalid arguments")
    );

    let unknown_rule = call(
        &mut server,
        2,
        "maat_explain_rule",
        json!({ "rule": "no.such-rule" }),
    );
    assert_eq!(unknown_rule["isError"], true);

    let empty = tempfile::tempdir().unwrap();
    let mut outside = Server::new(empty.path().to_path_buf(), None);
    let not_initialized = call(&mut outside, 3, "maat_rules", json!({}));
    assert_eq!(not_initialized["isError"], true);
    assert!(
        not_initialized["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("maat init")
    );
}
