#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn example() -> PathBuf {
    let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let target = std::env::temp_dir().join("maat-wasm-example-target");
    let status = Command::new(env!("CARGO"))
        .args([
            "build",
            "--quiet",
            "--release",
            "--locked",
            "-p",
            "maat-wasm-example",
            "--target",
            "wasm32-wasip1",
            "--target-dir",
        ])
        .arg(&target)
        .current_dir(&workspace)
        .status()
        .unwrap();
    assert!(
        status.success(),
        "building the example WebAssembly plugin failed"
    );
    let module = target.join("wasm32-wasip1/release/maat-wasm-example.wasm");
    let bytes = std::fs::read(&module).unwrap();
    assert_eq!(
        &bytes[..4],
        b"\0asm",
        "{} is not a WebAssembly module",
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

#[test]
fn webassembly_plugins_verify_with_read_only_access_and_nothing_else() {
    let wasm = example();
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    std::fs::create_dir_all(root.join(".maat")).unwrap();
    std::fs::create_dir_all(root.join("plugins")).unwrap();
    std::fs::create_dir_all(root.join("docs")).unwrap();
    std::fs::copy(&wasm, root.join("plugins/markdown.wasm")).unwrap();
    std::fs::write(root.join("README.md"), "# Project\n").unwrap();
    std::fs::write(root.join("docs/guide.md"), "no heading here\n").unwrap();
    std::fs::write(
        root.join(".maat/maat.toml"),
        "version = 1\n[plugins.markdown]\ncommand = [\"plugins/markdown.wasm\"]\n[rules.\"docs.headings\"]\nplugin = \"markdown\"\nrequirement = \"mandatory\"\n[rules.\"docs.probe\"]\nplugin = \"markdown\"\nrequirement = \"recommended\"\nconfig = { probe = true }\n",
    )
    .unwrap();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "docs"]);

    let failed = check(root, "docs.headings");
    assert_eq!(failed["outcome"], "failed", "{failed:#}");
    assert_eq!(
        failed["diagnostics"][0]["location"]["path"],
        "docs/guide.md"
    );
    assert!(
        failed["scope"]["assumptions"][0]
            .as_str()
            .unwrap()
            .contains("WebAssembly")
    );

    std::fs::write(root.join("docs/guide.md"), "# Guide\n").unwrap();
    assert_eq!(check(root, "docs.headings")["outcome"], "passed");

    let probe = check(root, "docs.probe");
    let seen: Vec<&str> = probe["scope"]["assumptions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap())
        .collect();
    assert_eq!(
        &seen[..5],
        ["read=yes", "write=no", "delete=no", "outside=no", "env=0"],
        "{probe:#}"
    );
    assert!(root.join("README.md").exists());
    assert!(!root.join("leak.txt").exists());
}
