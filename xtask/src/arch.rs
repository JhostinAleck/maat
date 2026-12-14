use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde_json::Value;

const ALLOWED: &[(&str, &[&str])] = &[
    (
        "maat-protocol",
        &[
            "maat-domain",
            "serde",
            "serde_json",
            "schemars",
            "thiserror",
        ],
    ),
    (
        "maat-policy",
        &[
            "maat-domain",
            "maat-trust",
            "serde",
            "serde_json",
            "schemars",
            "thiserror",
            "toml",
            "sha2",
            "globset",
            "toml_edit",
        ],
    ),
    (
        "maat-plugin-architecture",
        &[
            "maat-domain",
            "maat-protocol",
            "serde",
            "serde_json",
            "globset",
            "ignore",
            "oxc_allocator",
            "oxc_parser",
            "oxc_span",
        ],
    ),
    ("maat-domain", &["serde", "schemars", "thiserror"]),
    (
        "maat-wasm",
        &["wasmi", "wasmi_wasi", "wiggle", "wasmtime", "wasmtime-wasi"],
    ),
    (
        "maat-wasm-example",
        &["maat-domain", "maat-protocol", "serde_json"],
    ),
    (
        "maat-wasm-component-example",
        &["maat-wasm-example", "wit-bindgen"],
    ),
    (
        "maat-trust",
        &["maat-domain", "serde", "schemars", "thiserror"],
    ),
    (
        "maat-plugin-command",
        &[
            "maat-domain",
            "maat-protocol",
            "maat-machines",
            "serde",
            "serde_json",
        ],
    ),
    (
        "maat-machines",
        &[
            "maat-domain",
            "maat-protocol",
            "serde",
            "serde_json",
            "schemars",
        ],
    ),
    (
        "maat-routines",
        &["maat-domain", "serde", "serde_json", "schemars", "sha2"],
    ),
    (
        "maat-features",
        &[
            "maat-domain",
            "maat-protocol",
            "maat-machines",
            "serde",
            "serde_json",
            "schemars",
            "thiserror",
            "toml",
            "globset",
            "ignore",
        ],
    ),
    (
        "maat-engine",
        &[
            "maat-domain",
            "maat-trust",
            "maat-policy",
            "maat-protocol",
            "maat-features",
            "maat-machines",
            "maat-routines",
            "maat-wasm",
            "ed25519-dalek",
            "getrandom",
            "serde",
            "serde_json",
            "schemars",
            "sha2",
            "thiserror",
        ],
    ),
    (
        "maat-mcp",
        &["maat-engine", "serde", "serde_json", "schemars"],
    ),
    (
        "maat-cli",
        &[
            "maat-engine",
            "maat-mcp",
            "maat-plugin-architecture",
            "maat-plugin-command",
            "serde",
            "serde_json",
            "schemars",
            "anyhow",
            "clap",
            "tiny_http",
            "landlock",
            "seccompiler",
            "maat-sandbox-windows",
        ],
    ),
    ("maat-sandbox-windows", &["windows-sys"]),
    ("xtask", &["maat-cli", "serde_json", "anyhow", "sha2"]),
];

pub(crate) fn run() -> Result<()> {
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--no-deps", "--locked"])
        .current_dir(crate::root())
        .output()?;
    if !output.status.success() {
        bail!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let metadata: Value = serde_json::from_slice(&output.stdout)?;
    let allowed: BTreeMap<&str, BTreeSet<&str>> = ALLOWED
        .iter()
        .map(|(krate, deps)| (*krate, deps.iter().copied().collect()))
        .collect();

    let mut violations = Vec::new();
    for package in metadata["packages"].as_array().context("packages")? {
        let name = package["name"].as_str().context("package name")?;
        let Some(permitted) = allowed.get(name) else {
            violations.push(format!("{name}: crate not declared in xtask/src/arch.rs"));
            continue;
        };
        for dep in package["dependencies"].as_array().context("dependencies")? {
            let dep_name = dep["name"].as_str().context("dependency name")?;
            let is_dev = dep["kind"].as_str() == Some("dev");
            if !is_dev && !permitted.contains(dep_name) {
                violations.push(format!("{name} -> {dep_name}: dependency not allowed"));
            }
        }
    }
    if !violations.is_empty() {
        bail!("architecture violations:\n  {}", violations.join("\n  "));
    }
    println!("arch: ok");
    Ok(())
}
