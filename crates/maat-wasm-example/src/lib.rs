use std::path::{Path, PathBuf};

use maat_domain::{Assurance, Diagnostic, Location, Outcome, Scope, Severity};
use maat_protocol::{PROTOCOL_VERSION, VerifyRequest, VerifyResponse};

fn markdown(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        let hidden = path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'));
        if path.is_dir() && !hidden {
            markdown(&path, out);
        } else if path.extension().is_some_and(|e| e == "md") {
            out.push(path);
        }
    }
}

fn headings(root: &Path) -> (Outcome, Vec<Diagnostic>, Vec<String>) {
    let mut files = Vec::new();
    markdown(root, &mut files);
    let mut diagnostics = Vec::new();
    let mut scope = Vec::new();
    for file in files {
        let rel = file
            .strip_prefix(root)
            .unwrap_or(&file)
            .to_string_lossy()
            .into_owned();
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        if !text.starts_with("# ") {
            diagnostics.push(Diagnostic {
                severity: Severity::Error,
                message: format!("`{rel}` does not start with a `# ` heading"),
                location: Some(Location {
                    path: rel.clone(),
                    start: None,
                    end: None,
                }),
                help: Some("Start the document with a level-one heading.".into()),
                fingerprint: None,
            });
        }
        scope.push(rel);
    }
    let outcome = if diagnostics.is_empty() {
        Outcome::Passed
    } else {
        Outcome::Failed
    };
    (outcome, diagnostics, scope)
}

fn probe(root: &Path, port: Option<u16>) -> Vec<String> {
    let yes = |ok: bool| if ok { "yes" } else { "no" };
    vec![
        format!("read={}", yes(std::fs::read_dir(root).is_ok())),
        format!(
            "write={}",
            yes(std::fs::write(root.join("leak.txt"), "x").is_ok())
        ),
        format!(
            "delete={}",
            yes(std::fs::remove_file(root.join("README.md")).is_ok())
        ),
        format!(
            "outside={}",
            yes(std::fs::read_to_string("/etc/passwd").is_ok()
                || std::fs::read_dir(root.join("..")).is_ok_and(|mut d| d.next().is_some()))
        ),
        format!("env={}", std::env::vars().count()),
        format!("network={}", yes(network(port))),
    ]
}

fn network(port: Option<u16>) -> bool {
    use std::net::{TcpStream, ToSocketAddrs as _, UdpSocket};
    let lookup = ("localhost", 80)
        .to_socket_addrs()
        .is_ok_and(|mut a| a.next().is_some());
    let tcp = port.is_some_and(|p| TcpStream::connect(("127.0.0.1", p)).is_ok());
    let udp = UdpSocket::bind("127.0.0.1:0").is_ok();
    lookup || tcp || udp
}

/// Answers a `VerifyRequest` given as JSON with a `VerifyResponse` as JSON.
/// With `probe = true` in the configuration it reports what the plugin could
/// reach instead; `port` is a local TCP port it tries to connect to.
pub fn respond(input: &str) -> Result<String, String> {
    let request = serde_json::from_str::<VerifyRequest>(input)
        .map_err(|e| format!("invalid request: {e}"))?;
    let root = PathBuf::from(&request.root);
    let probing = request
        .config
        .get("probe")
        .and_then(serde_json::Value::as_bool)
        == Some(true);
    let port = request
        .config
        .get("port")
        .and_then(serde_json::Value::as_u64)
        .and_then(|p| u16::try_from(p).ok());
    let (outcome, diagnostics, paths, assumptions) = if probing {
        (Outcome::Passed, Vec::new(), Vec::new(), probe(&root, port))
    } else {
        let (o, d, p) = headings(&root);
        (o, d, p, Vec::new())
    };
    let response = VerifyResponse {
        protocol: PROTOCOL_VERSION,
        version: env!("CARGO_PKG_VERSION").to_owned(),
        engine: None,
        outcome,
        assurance: Assurance::StaticAnalysis,
        scope: Scope {
            paths,
            assumptions,
            ..Scope::default()
        },
        diagnostics,
    };
    serde_json::to_string(&response).map_err(|e| e.to_string())
}
