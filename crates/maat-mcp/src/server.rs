use std::io::{BufRead, Write};
use std::path::PathBuf;

use serde_json::{Map, Value, json};

use crate::protocol::{
    INVALID_PARAMS, INVALID_REQUEST, LEGACY_VERSIONS, META_PROTOCOL_VERSION, META_SERVER_INFO,
    METHOD_NOT_FOUND, MODERN_VERSIONS, PARSE_ERROR, UNSUPPORTED_PROTOCOL_VERSION, error, result,
    server_info, supported_versions,
};
use crate::tools::{Tools, definitions};

pub const INSTRUCTIONS: &str = "MAAT governs this repository with policies and verifiable evidence. Before you finish a task, call maat_gate with gate \"merge\" and fix every finding it reports; a task is done only when the verdict is allow. Use maat_rules and maat_explain_rule to learn the constraints, and maat_features_for_paths to see which features and rules a change affects. Policies cannot be changed or approved through this server.";

const TOOLS_TTL_MS: u64 = 3_600_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Era {
    Modern,
    Legacy,
}

#[derive(Debug)]
pub struct Server {
    tools: Tools,
    legacy_version: Option<String>,
}

fn meta_version(params: &Value) -> Option<&str> {
    params
        .get("_meta")
        .and_then(|m| m.get(META_PROTOCOL_VERSION))
        .and_then(Value::as_str)
}

fn complete(mut value: Value, cacheable: bool) -> Value {
    if let Some(obj) = value.as_object_mut() {
        obj.insert("resultType".into(), json!("complete"));
        let mut meta = Map::new();
        meta.insert(META_SERVER_INFO.into(), server_info());
        obj.insert("_meta".into(), Value::Object(meta));
        if cacheable {
            obj.insert("ttlMs".into(), json!(TOOLS_TTL_MS));
            obj.insert("cacheScope".into(), json!("private"));
        }
    }
    value
}

impl Server {
    pub const fn new(dir: PathBuf, maat_exe: Option<PathBuf>) -> Self {
        Self {
            tools: Tools::new(dir, maat_exe),
            legacy_version: None,
        }
    }

    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        let reply = match serde_json::from_str::<Value>(line) {
            Ok(message) => self.handle(&message),
            Err(e) => Some(error(
                &Value::Null,
                PARSE_ERROR,
                &format!("parse error: {e}"),
                None,
            )),
        };
        reply.map(|r| r.to_string())
    }

    pub fn handle(&mut self, message: &Value) -> Option<Value> {
        let Some(obj) = message.as_object() else {
            return Some(error(
                &Value::Null,
                INVALID_REQUEST,
                "expected a single JSON-RPC object",
                None,
            ));
        };
        let id = obj.get("id").cloned();
        if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
            return Some(error(
                &id.unwrap_or(Value::Null),
                INVALID_REQUEST,
                "jsonrpc must be \"2.0\"",
                None,
            ));
        }
        let method = obj.get("method").and_then(Value::as_str)?;
        let id = id?;
        let params = obj.get("params").cloned().unwrap_or_else(|| json!({}));
        Some(self.request(&id, method, &params))
    }

    fn request(&mut self, id: &Value, method: &str, params: &Value) -> Value {
        if method == "initialize" {
            return self.initialize(id, params);
        }
        let era = match meta_version(params) {
            Some(v) if MODERN_VERSIONS.contains(&v) => Era::Modern,
            Some(v) => {
                return error(
                    id,
                    UNSUPPORTED_PROTOCOL_VERSION,
                    "Unsupported protocol version",
                    Some(json!({ "supported": MODERN_VERSIONS, "requested": v })),
                );
            }
            None if self.legacy_version.is_some() => Era::Legacy,
            None if method == "server/discover" => Era::Modern,
            None => {
                return error(
                    id,
                    INVALID_PARAMS,
                    &format!(
                        "missing `_meta.{META_PROTOCOL_VERSION}`; send it on every request, or call `initialize` first"
                    ),
                    Some(json!({ "supported": supported_versions() })),
                );
            }
        };
        match (method, era) {
            ("server/discover", Era::Modern | Era::Legacy) => {
                result(id, complete(Self::discover(), true))
            }
            ("ping", Era::Legacy) => result(id, json!({})),
            ("tools/list", Era::Modern) => {
                result(id, complete(json!({ "tools": definitions() }), true))
            }
            ("tools/list", Era::Legacy) => result(id, json!({ "tools": definitions() })),
            ("tools/call", era) => self.call(id, params, era),
            (_, Era::Modern | Era::Legacy) => error(
                id,
                METHOD_NOT_FOUND,
                &format!("method not found: {method}"),
                None,
            ),
        }
    }

    fn discover() -> Value {
        json!({
            "supportedVersions": supported_versions(),
            "capabilities": { "tools": { "listChanged": false } },
            "instructions": INSTRUCTIONS,
        })
    }

    fn initialize(&mut self, id: &Value, params: &Value) -> Value {
        let requested = params
            .get("protocolVersion")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let chosen = if LEGACY_VERSIONS.contains(&requested) {
            requested
        } else {
            LEGACY_VERSIONS[0]
        };
        self.legacy_version = Some(chosen.to_owned());
        result(
            id,
            json!({
                "protocolVersion": chosen,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": server_info(),
                "instructions": INSTRUCTIONS,
            }),
        )
    }

    fn call(&self, id: &Value, params: &Value, era: Era) -> Value {
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return error(id, INVALID_PARAMS, "tools/call requires `name`", None);
        };
        let args = params.get("arguments").cloned().unwrap_or(Value::Null);
        let outcome = match self.tools.call(name, &args) {
            Ok(outcome) => outcome,
            Err(unknown) => {
                return error(
                    id,
                    INVALID_PARAMS,
                    &format!("Unknown tool: {}", unknown.0),
                    None,
                );
            }
        };
        let mut body = json!({
            "content": [{ "type": "text", "text": outcome.text }],
            "isError": outcome.is_error,
        });
        if let (Some(structured), Some(obj)) = (outcome.structured, body.as_object_mut()) {
            obj.insert("structuredContent".into(), structured);
        }
        match era {
            Era::Modern => result(id, complete(body, false)),
            Era::Legacy => result(id, body),
        }
    }
}

pub fn run_stdio(dir: PathBuf, maat_exe: Option<PathBuf>) -> std::io::Result<()> {
    let mut server = Server::new(dir, maat_exe);
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = server.handle_line(&line) {
            writeln!(stdout, "{reply}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}
