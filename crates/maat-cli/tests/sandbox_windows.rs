#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::panic)]

use std::net::{TcpListener, UdpSocket};
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

// Windows Server denies AppContainers the NUL device, so the probe sends what
// it discards to its private temporary directory instead of `nul`.
const PROBE: &str = r#"@echo off
findstr "^" > "%TEMP%\stdin.txt" 2>&1
set s=no
type "%USERPROFILE%\secret.txt" > "%TEMP%\secret.txt" 2>&1 && set s=yes
set w=no
(echo x> leaked.txt) 2> "%TEMP%\leak.txt" && set w=yes
set t=no
(echo x> "%TEMP%\scratch.txt") 2> "%TEMP%\scratch.err" && set t=yes
set r=no
type probe.cmd > "%TEMP%\probe.txt" 2>&1 && set r=yes
curl.exe -s -m 3 -o "%TEMP%\tcp.txt" http://127.0.0.1:%MAAT_PROBE_PORT%/ 2> "%TEMP%\tcp.err"
curl.exe -s -m 3 -o "%TEMP%\udp.txt" tftp://127.0.0.1:%MAAT_PROBE_PORT%/probe 2> "%TEMP%\udp.err"
set d=no
nslookup example.com 1.1.1.1 > "%TEMP%\dns.txt" 2>&1
findstr /c:"Addresses" "%TEMP%\dns.txt" > "%TEMP%\dns.out" 2>&1 && set d=yes
echo {"protocol":1,"version":"1","outcome":"passed","assurance":"static_analysis","scope":{"paths":[],"assumptions":["secret=%s%","write=%w%","tmp=%t%","repo=%r%","dns=%d%"]}}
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
            "-c",
            "core.autocrlf=false",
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
    let datagrams = UdpSocket::bind(("127.0.0.1", port)).unwrap();
    datagrams.set_nonblocking(true).unwrap();
    let connected = Arc::new(AtomicBool::new(false));
    let seen = connected.clone();
    let datagram = Arc::new(AtomicBool::new(false));
    let received = datagram.clone();
    let stop = Arc::new(AtomicBool::new(false));
    let done = stop.clone();
    let server = std::thread::spawn(move || {
        // Checks once more after `stop`, so a datagram sent just before the
        // plugin exited is still seen.
        loop {
            let stopping = done.load(Ordering::Relaxed);
            if listener.accept().is_ok() {
                seen.store(true, Ordering::Relaxed);
            }
            if datagrams.recv(&mut [0; 64]).is_ok() {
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
    std::fs::write(root.join("probe.cmd"), PROBE.replace('\n', "\r\n")).unwrap();
    std::fs::write(
        root.join(".maat/maat.toml"),
        format!(
            "version = 1\n[plugins.probe]\ncommand = [\"cmd.exe\", \"/d\", \"/c\", \"probe.cmd\"]\nenv = [\"MAAT_PROBE_PORT\"]\nisolation = \"{isolation}\"\n[rules.\"probe.run\"]\nplugin = \"probe\"\nrequirement = \"mandatory\"\n"
        ),
    )
    .unwrap();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "probe"]);

    let out = Command::new(env!("CARGO_BIN_EXE_maat"))
        .args(["check", "--rule", "probe.run", "--format", "json"])
        .current_dir(root)
        .env("USERPROFILE", home.path())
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
fn an_appcontainer_plugin_cannot_read_home_write_the_repository_or_use_the_network() {
    let probe = probe("sandbox");
    assert_eq!(
        probe.assumptions,
        ["secret=no", "write=no", "tmp=yes", "repo=yes", "dns=no"],
        "inside the AppContainer"
    );
    assert!(!probe.tcp, "the confined plugin connected over TCP");
    // Windows lets an AppContainer send UDP datagrams to loopback, so
    // `probe.udp` is not asserted here (ADR-0028); `dns=no` checks that UDP
    // to another host is blocked.
}

#[test]
fn an_unisolated_plugin_can_and_the_evidence_says_so() {
    let probe = probe("none");
    assert_eq!(
        &probe.assumptions[..4],
        ["secret=yes", "write=yes", "tmp=yes", "repo=yes"]
    );
    // `dns` depends on the machine having internet access, so it is not
    // asserted here.
    assert!(probe.assumptions[5].contains("without isolation"));
    assert!(probe.tcp);
    assert!(
        probe.udp,
        "the probe could not send UDP even without isolation"
    );
}
