#![cfg(any(target_os = "macos", target_os = "linux"))]
#![allow(clippy::unwrap_used, clippy::panic)]

use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const PROBE: &str = r#"#!/bin/sh
cat > /dev/null
s=no; cat "$HOME/secret.txt" > /dev/null 2>&1 && s=yes
w=no; (echo x > leaked.txt) 2> /dev/null && w=yes
t=no; (echo x > "$TMPDIR/scratch.txt") 2> /dev/null && t=yes
r=no; cat probe.sh > /dev/null 2>&1 && r=yes
curl -s -m 3 "http://127.0.0.1:$MAAT_PROBE_PORT/" > /dev/null 2>&1
printf '{"protocol":1,"version":"1","outcome":"passed","assurance":"static_analysis","scope":{"paths":[],"assumptions":["secret=%s","write=%s","tmp=%s","repo=%s"]}}' $s $w $t $r
"#;

fn git(root: &Path, args: &[&str]) {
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
        .current_dir(root)
        .status()
        .unwrap();
    assert!(status.success());
}

fn probe(isolation: &str) -> (Vec<String>, bool) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let connected = Arc::new(AtomicBool::new(false));
    let seen = connected.clone();
    let stop = Arc::new(AtomicBool::new(false));
    let done = stop.clone();
    let server = std::thread::spawn(move || {
        while !done.load(Ordering::Relaxed) {
            if listener.accept().is_ok() {
                seen.store(true, Ordering::Relaxed);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    });

    let home = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join("secret.txt"), "token").unwrap();
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    std::fs::create_dir_all(root.join(".maat")).unwrap();
    std::fs::write(root.join("probe.sh"), PROBE).unwrap();
    std::fs::write(
        root.join(".maat/maat.toml"),
        format!(
            "version = 1\n[plugins.probe]\ncommand = [\"sh\", \"probe.sh\"]\nenv = [\"MAAT_PROBE_PORT\"]\nisolation = \"{isolation}\"\n[rules.\"probe.run\"]\nplugin = \"probe\"\nrequirement = \"mandatory\"\n"
        ),
    )
    .unwrap();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "probe"]);

    let out = Command::new(env!("CARGO_BIN_EXE_maat"))
        .args(["check", "--rule", "probe.run", "--format", "json"])
        .current_dir(root)
        .env("HOME", home.path())
        .env("MAAT_PROBE_PORT", port.to_string())
        .output()
        .unwrap();
    stop.store(true, Ordering::Relaxed);
    server.join().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)));
    let evidence = &report["results"][0]["evidence"];
    assert_eq!(evidence["outcome"], "passed", "{evidence:#}");
    let assumptions = evidence["scope"]["assumptions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap().to_owned())
        .collect();
    assert!(!root.join("leaked.txt").exists() || isolation == "none");
    (assumptions, connected.load(Ordering::Relaxed))
}

#[test]
fn a_sandboxed_plugin_cannot_read_home_write_the_repository_or_use_the_network() {
    let (assumptions, connected) = probe("sandbox");
    assert_eq!(
        assumptions,
        ["secret=no", "write=no", "tmp=yes", "repo=yes"],
        "inside the sandbox"
    );
    assert!(!connected, "the sandboxed plugin reached the network");
}

#[test]
fn an_unisolated_plugin_can_and_the_evidence_says_so() {
    let (assumptions, connected) = probe("none");
    assert_eq!(
        &assumptions[..4],
        ["secret=yes", "write=yes", "tmp=yes", "repo=yes"]
    );
    assert!(assumptions[4].contains("without isolation"));
    assert!(connected);
}
