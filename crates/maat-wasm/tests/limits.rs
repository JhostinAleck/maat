#![allow(clippy::unwrap_used)]

fn module(text: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("m.wat");
    std::fs::write(&path, text).unwrap();
    (dir, path)
}

#[test]
fn an_endless_plugin_runs_out_of_fuel() {
    let (dir, path) = module(r#"(module (func (export "_start") (loop (br 0))))"#);
    let error = maat_wasm::run(&path, dir.path(), b"", 1_000_000).unwrap_err();
    assert!(error.contains("ran out of fuel"), "{error}");
}

#[test]
fn exit_codes_and_missing_entry_points_are_reported() {
    let (dir, path) = module(
        r#"(module
            (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
            (memory (export "memory") 1)
            (func (export "_start") (call $exit (i32.const 7))))"#,
    );
    let finished = maat_wasm::run(&path, dir.path(), b"", 1_000_000).unwrap();
    assert_eq!(finished.exit_code, 7);
    let (dir, path) = module("(module)");
    assert!(
        maat_wasm::run(&path, dir.path(), b"", 1_000)
            .unwrap_err()
            .contains("_start")
    );
    std::fs::write(&path, "not wasm").unwrap();
    assert!(
        maat_wasm::run(&path, dir.path(), b"", 1_000)
            .unwrap_err()
            .contains("invalid")
    );
}
