#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn build(package: &str, target: &str, file: &str) -> PathBuf {
    let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let target_dir = std::env::temp_dir().join("maat-wasm-example-target");
    let status = Command::new(env!("CARGO"))
        .args([
            "build",
            "--quiet",
            "--release",
            "--locked",
            "-p",
            package,
            "--target",
            target,
            "--target-dir",
        ])
        .arg(&target_dir)
        .current_dir(&workspace)
        .status()
        .unwrap();
    assert!(status.success(), "building {package} for {target} failed");
    let module = target_dir.join(target).join("release").join(file);
    let bytes = std::fs::read(&module).unwrap();
    assert_eq!(
        &bytes[..4],
        b"\0asm",
        "{} is not WebAssembly",
        module.display()
    );
    module
}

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

fn repository(wasm: &Path, probe: &str) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    std::fs::create_dir_all(root.join(".maat")).unwrap();
    std::fs::create_dir_all(root.join("plugins")).unwrap();
    std::fs::create_dir_all(root.join("docs")).unwrap();
    std::fs::copy(wasm, root.join("plugins/markdown.wasm")).unwrap();
    std::fs::write(root.join("README.md"), "# Project\n").unwrap();
    std::fs::write(root.join("docs/guide.md"), "no heading here\n").unwrap();
    std::fs::write(
        root.join(".maat/maat.toml"),
        format!(
            "version = 1\n[plugins.markdown]\ncommand = [\"plugins/markdown.wasm\"]\n[rules.\"docs.headings\"]\nplugin = \"markdown\"\nrequirement = \"mandatory\"\n[rules.\"docs.probe\"]\nplugin = \"markdown\"\nrequirement = \"recommended\"\nconfig = {probe}\n"
        ),
    )
    .unwrap();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "docs"]);
    repo
}

fn check(root: &Path, rule: &str) -> serde_json::Value {
    let out = Command::new(env!("CARGO_BIN_EXE_maat"))
        .args(["check", "--rule", rule, "--format", "json"])
        .current_dir(root)
        .env("MAAT_PROBE_SECRET", "token")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)));
    report["results"][0]["evidence"].clone()
}

fn assumptions(evidence: &serde_json::Value) -> Vec<&str> {
    evidence["scope"]["assumptions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap())
        .collect()
}

fn verifies_headings_and_reaches_nothing_else(root: &Path) {
    let failed = check(root, "docs.headings");
    assert_eq!(failed["outcome"], "failed", "{failed:#}");
    assert_eq!(
        failed["diagnostics"][0]["location"]["path"],
        "docs/guide.md"
    );
    assert!(assumptions(&failed)[0].contains("WebAssembly"));

    std::fs::write(root.join("docs/guide.md"), "# Guide\n").unwrap();
    assert_eq!(check(root, "docs.headings")["outcome"], "passed");

    let probe = check(root, "docs.probe");
    assert_eq!(
        &assumptions(&probe)[..6],
        [
            "read=yes",
            "write=no",
            "delete=no",
            "outside=no",
            "env=0",
            "network=no"
        ],
        "{probe:#}"
    );
    assert!(root.join("README.md").exists());
    assert!(!root.join("leak.txt").exists());
}

#[test]
fn webassembly_plugins_verify_with_read_only_access_and_nothing_else() {
    let wasm = build(
        "maat-wasm-example",
        "wasm32-wasip1",
        "maat-wasm-example.wasm",
    );
    let repo = repository(&wasm, "{ probe = true }");
    verifies_headings_and_reaches_nothing_else(repo.path());
}

#[test]
fn webassembly_components_verify_with_read_only_access_and_nothing_else() {
    let wasm = build(
        "maat-wasm-component-example",
        "wasm32-wasip2",
        "maat_wasm_component_example.wasm",
    );
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let repo = repository(&wasm, &format!("{{ probe = true, port = {port} }}"));
    verifies_headings_and_reaches_nothing_else(repo.path());
    assert!(
        listener.accept().is_err(),
        "the component reached a socket on the host"
    );
}
