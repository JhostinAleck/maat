#![cfg(any(target_os = "macos", target_os = "linux"))]
#![allow(clippy::unwrap_used, clippy::panic)]

use std::net::{TcpListener, UdpSocket};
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
perl -MIO::Socket::INET -e 'IO::Socket::INET->new(PeerAddr => "127.0.0.1:$ENV{MAAT_PROBE_PORT}", Proto => "udp")->send("x")' 2> /dev/null
c=no; pbpaste > /dev/null 2>&1 && c=yes
k=no; kill -0 $PPID 2> /dev/null && k=yes
printf '{"protocol":1,"version":"1","outcome":"passed","assurance":"static_analysis","scope":{"paths":[],"assumptions":["secret=%s","write=%s","tmp=%s","repo=%s","clipboard=%s","signal=%s"]}}' $s $w $t $r $c $k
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

struct Probe {
    assumptions: Vec<String>,
    tcp: bool,
    udp: bool,
}

fn probe(isolation: &str) -> Probe {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let connected = Arc::new(AtomicBool::new(false));
    let seen = connected.clone();
    let datagram = Arc::new(AtomicBool::new(false));
    let received = datagram.clone();
    let stop = Arc::new(AtomicBool::new(false));
    let done = stop.clone();
    let datagrams = UdpSocket::bind(("127.0.0.1", port)).unwrap();
    datagrams.set_nonblocking(true).unwrap();
    let server = std::thread::spawn(move || {
        // Checks once more after `stop`, so a datagram sent just before the
        // plugin exited is still seen.
        loop {
            let stopping = done.load(Ordering::Relaxed);
            if listener.accept().is_ok() {
                seen.store(true, Ordering::Relaxed);
            }
            if datagrams.recv(&mut [0; 8]).is_ok() {
                received.store(true, Ordering::Relaxed);
            }
            if stopping {
                break;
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
    Probe {
        assumptions,
        tcp: connected.load(Ordering::Relaxed),
        udp: datagram.load(Ordering::Relaxed),
    }
}

#[test]
fn a_sandboxed_plugin_cannot_read_home_write_the_repository_or_use_the_network() {
    let probe = probe("sandbox");
    assert_eq!(
        &probe.assumptions[..4],
        ["secret=no", "write=no", "tmp=yes", "repo=yes"],
        "inside the sandbox"
    );
    assert!(!probe.tcp, "the sandboxed plugin connected over TCP");
    assert!(!probe.udp, "the sandboxed plugin sent a UDP datagram");
    if cfg!(target_os = "macos") {
        assert_eq!(
            &probe.assumptions[4..],
            ["clipboard=no", "signal=no"],
            "the sandboxed plugin reached other processes"
        );
    }
}

#[test]
fn an_unisolated_plugin_can_and_the_evidence_says_so() {
    let probe = probe("none");
    assert_eq!(
        &probe.assumptions[..4],
        ["secret=yes", "write=yes", "tmp=yes", "repo=yes"]
    );
    assert_eq!(probe.assumptions[5], "signal=yes");
    assert!(probe.assumptions[6].contains("without isolation"));
    assert!(probe.tcp);
    assert!(probe.udp);
}
