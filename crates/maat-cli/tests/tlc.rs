#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn tlc(jar: &str, dir: &Path, module: &str) -> String {
    let out = Command::new("java")
        .args([
            "-XX:+UseParallelGC",
            "-cp",
            jar,
            "tlc2.TLC",
            "-workers",
            "1",
            "-metadir",
        ])
        .arg(dir.join("states"))
        .args([
            "-config",
            &format!("{module}.cfg"),
            &format!("{module}.tla"),
        ])
        .current_dir(dir)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

fn distinct(output: &str) -> Option<usize> {
    output.lines().find_map(|l| {
        let (_, rest) = l.split_once(" states generated, ")?;
        rest.split_whitespace()
            .next()?
            .replace(',', "")
            .parse()
            .ok()
    })
}

fn export(file: &Path, dir: &Path, forbidden: &[&str]) -> serde_json::Value {
    let mut args = vec![
        "machine".to_owned(),
        "export".to_owned(),
        file.display().to_string(),
        "--out".to_owned(),
        dir.display().to_string(),
        "--format".to_owned(),
        "json".to_owned(),
    ];
    for f in forbidden {
        args.push("--forbidden".into());
        args.push((*f).to_owned());
    }
    let out = Command::new(env!("CARGO_BIN_EXE_maat"))
        .args(&args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn tlc_explores_exactly_the_states_maat_found_and_catches_forbidden_ones() {
    let Ok(jar) = std::env::var("MAAT_TLC_JAR") else {
        assert!(
            std::env::var_os("MAAT_REQUIRE_TLC").is_none(),
            "MAAT_REQUIRE_TLC is set but MAAT_TLC_JAR is not"
        );
        eprintln!("MAAT_TLC_JAR is not set; TLC is checked in CI");
        return;
    };
    let fixtures =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../packages/maat-playwright/e2e");
    for name in [
        "order.json",
        "document.json",
        "player.json",
        "semantics.json",
        "conflicts.json",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let export = export(&fixtures.join(name), dir.path(), &[]);
        let module = export["module"].as_str().unwrap();
        let output = tlc(&jar, dir.path(), module);
        assert!(
            output.contains("Model checking completed. No error has been found."),
            "{name}: {output}"
        );
        assert_eq!(
            distinct(&output),
            export["states"]
                .as_u64()
                .map(|n| usize::try_from(n).unwrap()),
            "{name}: {output}"
        );
    }
    let dir = tempfile::tempdir().unwrap();
    let export = export(&fixtures.join("order.json"), dir.path(), &["shipped"]);
    let output = tlc(&jar, dir.path(), export["module"].as_str().unwrap());
    assert!(output.contains("Invariant Allowed is violated"), "{output}");
}
