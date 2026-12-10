use std::io::Write as _;
use std::path::Path;

use anyhow::{Result, anyhow};
use maat_engine::domain::GateId;
use maat_engine::{
    EvidenceSource, GateRequest, Workspace, current_subject, evaluate_gate, feature_map, today,
};
use serde::Serialize;
use tiny_http::{Header, Method, Request, Response, Server};

mod assets {
    include!(concat!(env!("OUT_DIR"), "/ui_assets.rs"));
}

const FALLBACK: &str = "<!doctype html><meta charset=utf-8><title>MAAT</title><p>The MAAT UI was not built into this binary. Run <code>pnpm build</code> in <code>ui/</code> and rebuild <code>maat</code>. The API is available under <code>/api/</code>.</p>";

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "json" => "application/json",
        "ico" => "image/x-icon",
        "png" => "image/png",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

#[derive(Debug)]
pub struct Reply {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

impl Reply {
    fn json<T: Serialize>(value: &T) -> Self {
        match serde_json::to_vec(value) {
            Ok(body) => Self {
                status: 200,
                content_type: "application/json",
                body,
            },
            Err(e) => Self::error(500, &e.to_string()),
        }
    }

    fn error(status: u16, message: &str) -> Self {
        let body = serde_json::to_vec(&serde_json::json!({ "error": message })).unwrap_or_default();
        Self {
            status,
            content_type: "application/json",
            body,
        }
    }
}

pub fn host_allowed(host: Option<&str>, port: u16) -> bool {
    host.is_some_and(|h| h == format!("127.0.0.1:{port}") || h == format!("localhost:{port}"))
}

fn api(workspace: &Workspace, path: &str, query: &str) -> Result<Reply> {
    let today = today();
    let policy = workspace.load_policy(today)?;
    let subject = current_subject(&workspace.root)?;
    if path == "/api/feature-map" {
        return Ok(Reply::json(&feature_map(workspace, &policy, &subject)?));
    }
    if path == "/api/machine" {
        return Ok(machine(workspace, query));
    }
    if path == "/api/gates" {
        let gates: Vec<&GateId> = policy.gates.keys().collect();
        return Ok(Reply::json(&gates));
    }
    if let Some(id) = path.strip_prefix("/api/gates/") {
        let Ok(gate) = GateId::new(id) else {
            return Ok(Reply::error(400, "invalid gate id"));
        };
        if !policy.gates.contains_key(&gate) {
            return Ok(Reply::error(404, "unknown gate"));
        }
        let request = GateRequest {
            gate: &gate,
            base: None,
            policy_changes_approved: false,
            verification_changes_approved: false,
            source: EvidenceSource::Store,
        };
        return Ok(Reply::json(&evaluate_gate(
            workspace, &policy, &subject, &request, today,
        )?));
    }
    Ok(Reply::error(404, "unknown endpoint"))
}

fn decode(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(if b == b'+' { b' ' } else { b });
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn machine(workspace: &Workspace, query: &str) -> Reply {
    let Some(rel) = query
        .split('&')
        .find_map(|pair| pair.strip_prefix("path="))
        .and_then(decode)
    else {
        return Reply::error(400, "missing ?path=");
    };
    let inside = std::path::Path::new(&rel).components().all(|c| {
        matches!(
            c,
            std::path::Component::Normal(_) | std::path::Component::CurDir
        )
    });
    if !inside {
        return Reply::error(400, "path must stay inside the repository");
    }
    let Ok(text) = std::fs::read_to_string(workspace.root.join(&rel)) else {
        return Reply::error(404, "state machine not found");
    };
    match serde_json::from_str::<serde_json::Value>(&text) {
        Ok(json) => Reply::json(&maat_engine::machine::overview(&json)),
        Err(e) => Reply::error(422, &format!("not valid JSON: {e}")),
    }
}

fn asset(path: &str) -> Reply {
    let wanted = path.trim_start_matches('/');
    let wanted = if wanted.is_empty() {
        "index.html"
    } else {
        wanted
    };
    let found = assets::ASSETS.iter().find(|(p, _)| *p == wanted);
    let index = assets::ASSETS.iter().find(|(p, _)| *p == "index.html");
    match (found, index) {
        (Some((p, bytes)), _) => Reply {
            status: 200,
            content_type: content_type(p),
            body: bytes.to_vec(),
        },
        (None, Some((_, bytes))) if !wanted.contains('.') => Reply {
            status: 200,
            content_type: "text/html; charset=utf-8",
            body: bytes.to_vec(),
        },
        (None, None) if wanted == "index.html" => Reply {
            status: 200,
            content_type: "text/html; charset=utf-8",
            body: FALLBACK.as_bytes().to_vec(),
        },
        (None, _) => Reply::error(404, "not found"),
    }
}

pub fn route(
    workspace: &Workspace,
    method: &Method,
    url: &str,
    host: Option<&str>,
    port: u16,
) -> Reply {
    if !host_allowed(host, port) {
        return Reply::error(403, "requests must target 127.0.0.1 or localhost");
    }
    if *method != Method::Get {
        return Reply::error(405, "read-only server");
    }
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    if path.starts_with("/api/") {
        api(workspace, path, query).unwrap_or_else(|e| Reply::error(500, &format!("{e:#}")))
    } else {
        asset(path)
    }
}

const SECURITY_HEADERS: [(&str, &str); 3] = [
    ("Cache-Control", "no-store"),
    ("X-Content-Type-Options", "nosniff"),
    (
        "Content-Security-Policy",
        "default-src 'self'; style-src 'self' 'unsafe-inline'",
    ),
];

fn respond(request: Request, reply: Reply) {
    let mut response = Response::from_data(reply.body).with_status_code(reply.status);
    let headers = std::iter::once(("Content-Type", reply.content_type)).chain(SECURITY_HEADERS);
    for (name, value) in headers {
        if let Ok(h) = Header::from_bytes(name.as_bytes(), value.as_bytes()) {
            response = response.with_header(h);
        }
    }
    let _ = request.respond(response);
}

pub fn serve(dir: &Path, port: u16) -> Result<()> {
    let workspace = Workspace::discover(dir)?;
    let server = Server::http(("127.0.0.1", port))
        .map_err(|e| anyhow!("cannot listen on 127.0.0.1:{port}: {e}"))?;
    let port = server.server_addr().to_ip().map_or(port, |a| a.port());
    writeln!(
        std::io::stdout().lock(),
        "MAAT UI on http://127.0.0.1:{port}"
    )?;
    std::io::stdout().lock().flush()?;
    for request in server.incoming_requests() {
        let host = request
            .headers()
            .iter()
            .find(|h| h.field.equiv("Host"))
            .map(|h| h.value.as_str().to_owned());
        let reply = route(
            &workspace,
            request.method(),
            request.url(),
            host.as_deref(),
            port,
        );
        respond(request, reply);
    }
    Ok(())
}
