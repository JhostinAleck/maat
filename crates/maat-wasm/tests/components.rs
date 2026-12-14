#![allow(clippy::unwrap_used)]

fn component(core: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let text = format!(
        r#"(component
            (core module $m
                (memory (export "memory") 1)
                (func (export "realloc") (param i32 i32 i32 i32) (result i32) i32.const 1024)
                {core})
            (core instance $i (instantiate $m))
            (type $r (result string (error string)))
            (func (export "verify") (param "request" string) (result $r)
                (canon lift (core func $i "verify") (memory (core memory $i "memory")) (realloc (core func $i "realloc")))))"#
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plugin.wasm");
    std::fs::write(&path, wat::parse_str(text).unwrap()).unwrap();
    (dir, path)
}

#[test]
fn an_endless_component_runs_out_of_fuel() {
    let (dir, path) = component(
        r#"(func (export "verify") (param i32 i32) (result i32) (loop (br 0)) unreachable)"#,
    );
    let error = maat_wasm::run(&path, dir.path(), b"{}", 1_000_000).unwrap_err();
    assert!(error.contains("ran out of fuel"), "{error}");
}

#[test]
fn a_component_returns_its_response_or_the_reason_it_could_not_verify() {
    let answer = |discriminant: &str, text: &str| {
        format!(
            r#"(data (i32.const 0) "\{discriminant}\00\00\00\10\00\00\00\{:02x}\00\00\00")
               (data (i32.const 16) "{text}")
               (func (export "verify") (param i32 i32) (result i32) i32.const 0)"#,
            text.len()
        )
    };
    let (dir, path) = component(&answer("00", "{}"));
    let finished = maat_wasm::run(&path, dir.path(), b"{}", 1_000_000).unwrap();
    assert_eq!(finished.exit_code, 0);
    assert_eq!(finished.stdout, b"{}");

    let (dir, path) = component(&answer("01", "no tool"));
    let error = maat_wasm::run(&path, dir.path(), b"{}", 1_000_000).unwrap_err();
    assert!(error.contains("could not verify: no tool"), "{error}");
}

#[test]
fn a_component_without_verify_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plugin.wasm");
    std::fs::write(&path, wat::parse_str("(component)").unwrap()).unwrap();
    let error = maat_wasm::run(&path, dir.path(), b"{}", 1_000).unwrap_err();
    assert!(error.contains("does not export `verify`"), "{error}");
}
