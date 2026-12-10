use std::fmt::Write as _;
use std::io::{Read as _, Write as _};
use std::path::Path;

use anyhow::{Result, anyhow};
use maat_engine::domain::GateId;
use maat_engine::{
    EvidenceSource, GateRequest, PolicyEditRequest, Workspace, apply_policy_edit, current_subject,
    evaluate_gate, feature_map, policy_view, preview_policy_edit, today,
};
use serde::Serialize;
use tiny_http::{Header, Method, Request, Response, Server};

mod assets {
    include!(concat!(env!("OUT_DIR"), "/ui_assets.rs"));
}

const FALLBACK: &str = "<!doctype html><head><meta charset=utf-8></head><title>MAAT</title><p>The MAAT UI was not built into this binary. Run <code>pnpm build</code> in <code>ui/</code> and rebuild <code>maat</code>. The API is available under <code>/api/</code>.</p>";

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

pub const TOKEN_HEADER: &str = "X-Maat-Token";
const MAX_BODY: u64 = 64 * 1024;

pub fn session_token() -> String {
    let mut bytes = [0u8; 32];
    let from_os = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes));
    if from_os.is_err() {
        use std::hash::{BuildHasher as _, Hasher as _};
        for (i, chunk) in bytes.chunks_mut(8).enumerate() {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_usize(i);
            h.write_u128(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos()),
            );
            chunk.copy_from_slice(&h.finish().to_le_bytes());
        }
    }
    bytes.iter().fold(String::with_capacity(64), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

#[derive(Debug, Clone, Copy)]
pub struct Incoming<'a> {
    pub method: &'a Method,
    pub url: &'a str,
    pub host: Option<&'a str>,
    pub token: Option<&'a str>,
    pub content_type: Option<&'a str>,
    pub body: &'a [u8],
}

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

fn edit_api(
    workspace: &Workspace,
    path: &str,
    req: &Incoming<'_>,
    token: Option<&str>,
) -> Result<Reply> {
    let Some(expected) = token else {
        return Ok(Reply::error(403, "the UI was started without --edit"));
    };
    if !req.token.is_some_and(|t| same(t, expected)) {
        return Ok(Reply::error(403, "missing or wrong X-Maat-Token"));
    }
    if !req
        .content_type
        .is_some_and(|c| c.starts_with("application/json"))
    {
        return Ok(Reply::error(415, "send application/json"));
    }
    let Ok(edit) = serde_json::from_slice::<PolicyEditRequest>(req.body) else {
        return Ok(Reply::error(400, "the body must be {\"changes\": [...]}"));
    };
    let today = today();
    match path {
        "/api/policy/preview" => Ok(Reply::json(&preview_policy_edit(
            workspace,
            &edit.changes,
            today,
        )?)),
        "/api/policy/apply" => Ok(Reply::json(&apply_policy_edit(
            workspace,
            &edit.changes,
            today,
        )?)),
        _ => Ok(Reply::error(404, "unknown endpoint")),
    }
}

pub fn host_allowed(host: Option<&str>, port: u16) -> bool {
    host.is_some_and(|h| h == format!("127.0.0.1:{port}") || h == format!("localhost:{port}"))
}

fn api(workspace: &Workspace, path: &str, query: &str, editable: bool) -> Result<Reply> {
    let today = today();
    let policy = workspace.load_policy(today)?;
    if path == "/api/policy" {
        return Ok(Reply::json(&policy_view(&policy, editable)));
    }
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

fn with_token(html: &[u8], token: Option<&str>) -> Vec<u8> {
    let Some(token) = token else {
        return html.to_vec();
    };
    let text = String::from_utf8_lossy(html);
    let meta = format!("<head><meta name=\"maat-token\" content=\"{token}\">");
    text.replacen("<head>", &meta, 1).into_bytes()
}

fn asset(path: &str, token: Option<&str>) -> Reply {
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
            body: if *p == "index.html" {
                with_token(bytes, token)
            } else {
                bytes.to_vec()
            },
        },
        (None, Some((_, bytes))) if !wanted.contains('.') => Reply {
            status: 200,
            content_type: "text/html; charset=utf-8",
            body: with_token(bytes, token),
        },
        (None, None) if wanted == "index.html" => Reply {
            status: 200,
            content_type: "text/html; charset=utf-8",
            body: with_token(FALLBACK.as_bytes(), token),
        },
        (None, _) => Reply::error(404, "not found"),
    }
}

pub fn route(workspace: &Workspace, req: &Incoming<'_>, port: u16, token: Option<&str>) -> Reply {
    if !host_allowed(req.host, port) {
        return Reply::error(403, "requests must target 127.0.0.1 or localhost");
    }
    let (path, query) = req.url.split_once('?').unwrap_or((req.url, ""));
    let failed = |e: anyhow::Error| Reply::error(500, &format!("{e:#}"));
    match req.method {
        Method::Post if path.starts_with("/api/policy/") => {
            edit_api(workspace, path, req, token).unwrap_or_else(failed)
        }
        Method::Get if path.starts_with("/api/") => {
            api(workspace, path, query, token.is_some()).unwrap_or_else(failed)
        }
        Method::Get => asset(path, token),
        Method::Head
        | Method::Post
        | Method::Put
        | Method::Delete
        | Method::Connect
        | Method::Options
        | Method::Trace
        | Method::Patch
        | Method::NonStandard(_) => Reply::error(405, "method not allowed"),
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

pub fn serve(dir: &Path, port: u16, edit: bool) -> Result<()> {
    let workspace = Workspace::discover(dir)?;
    let token = edit.then(session_token);
    let server = Server::http(("127.0.0.1", port))
        .map_err(|e| anyhow!("cannot listen on 127.0.0.1:{port}: {e}"))?;
    let port = server.server_addr().to_ip().map_or(port, |a| a.port());
    let mode = if edit {
        " (policy editing enabled)"
    } else {
        ""
    };
    writeln!(
        std::io::stdout().lock(),
        "MAAT UI on http://127.0.0.1:{port}{mode}"
    )?;
    std::io::stdout().lock().flush()?;
    for mut request in server.incoming_requests() {
        let header = |name: &'static str| {
            request
                .headers()
                .iter()
                .find(|h| h.field.equiv(name))
                .map(|h| h.value.as_str().to_owned())
        };
        let (host, sent, content_type) =
            (header("Host"), header(TOKEN_HEADER), header("Content-Type"));
        let mut body = Vec::new();
        let _ = request.as_reader().take(MAX_BODY).read_to_end(&mut body);
        let method = request.method().clone();
        let url = request.url().to_owned();
        let incoming = Incoming {
            method: &method,
            url: &url,
            host: host.as_deref(),
            token: sent.as_deref(),
            content_type: content_type.as_deref(),
            body: &body,
        };
        let reply = route(&workspace, &incoming, port, token.as_deref());
        respond(request, reply);
    }
    Ok(())
}
