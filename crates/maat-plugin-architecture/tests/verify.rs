#![allow(clippy::unwrap_used)]

use std::path::Path;

use maat_domain::{Outcome, RuleId, Severity};
use maat_plugin_architecture::verify;
use maat_protocol::{PROTOCOL_VERSION, VerifyRequest, VerifyResponse};

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn config() -> serde_json::Value {
    serde_json::json!({
        "layers": {
            "domain": "src/domain/**",
            "application": "src/application/**",
            "infrastructure": ["src/infrastructure/**"]
        },
        "allow": { "application": ["domain"], "infrastructure": ["domain", "application"] },
        "deny_packages": { "domain": ["pg"] }
    })
}

fn run(root: &Path, config: serde_json::Value, exclude: &[&str]) -> VerifyResponse {
    verify(&VerifyRequest {
        protocol: PROTOCOL_VERSION,
        rule: RuleId::new("architecture.layers").unwrap(),
        config,
        root: root.to_string_lossy().into_owned(),
        exclude: exclude.iter().map(|s| (*s).to_owned()).collect(),
    })
}

fn clean_repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "src/domain/order.ts",
        "export interface Order { id: string }\n",
    );
    write(
        root,
        "src/application/place-order.ts",
        "import type { Order } from '../domain/order';\nexport const place = (o: Order) => o;\n",
    );
    write(
        root,
        "src/infrastructure/db.ts",
        "import { place } from '../application/place-order.js';\nimport pg from 'pg';\nexport { place, pg };\n",
    );
    dir
}

#[test]
fn clean_layers_pass() {
    let dir = clean_repo();
    let res = run(dir.path(), config(), &[]);
    assert_eq!(res.outcome, Outcome::Passed, "{:?}", res.diagnostics);
}

#[test]
fn domain_importing_infrastructure_fails_with_location() {
    let dir = clean_repo();
    write(
        dir.path(),
        "src/domain/order.ts",
        "\nimport { pg } from '../infrastructure/db';\nexport interface Order { id: string }\n",
    );
    let res = run(dir.path(), config(), &[]);
    assert_eq!(res.outcome, Outcome::Failed);
    let d = res
        .diagnostics
        .iter()
        .find(|d| d.severity == Severity::Error)
        .unwrap();
    let loc = d.location.as_ref().unwrap();
    assert_eq!(loc.path, "src/domain/order.ts");
    assert_eq!(loc.start.unwrap().line, 2);
    assert!(
        d.message
            .contains("layer `domain` must not depend on layer `infrastructure`")
    );
    assert!(d.help.as_ref().unwrap().contains("no other layer"));
}

#[test]
fn denied_packages_fail() {
    let dir = clean_repo();
    write(
        dir.path(),
        "src/domain/order.ts",
        "import { Pool } from 'pg/lib';\nexport const p = Pool;\n",
    );
    let res = run(dir.path(), config(), &[]);
    assert_eq!(res.outcome, Outcome::Failed);
    assert!(res.diagnostics[0].message.contains("package `pg`"));
}

#[test]
fn reexports_and_literal_dynamic_imports_are_checked() {
    let dir = clean_repo();
    write(
        dir.path(),
        "src/domain/a.ts",
        "export * from '../infrastructure/db';\n",
    );
    write(
        dir.path(),
        "src/domain/b.ts",
        "export const load = () => import('../infrastructure/db');\n",
    );
    let res = run(dir.path(), config(), &[]);
    let errors = res
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    assert_eq!((res.outcome, errors), (Outcome::Failed, 2));
}

#[test]
fn computed_dynamic_imports_are_inconclusive() {
    let dir = clean_repo();
    write(
        dir.path(),
        "src/domain/c.ts",
        "export const load = (m: string) => import(m);\n",
    );
    assert_eq!(run(dir.path(), config(), &[]).outcome, Outcome::Unknown);
    let mut lenient = config();
    lenient["ignore_dynamic_imports"] = serde_json::json!(true);
    assert_eq!(run(dir.path(), lenient, &[]).outcome, Outcome::Passed);
}

#[test]
fn unparsable_files_are_inconclusive() {
    let dir = clean_repo();
    write(dir.path(), "src/domain/broken.ts", "export const = ;\n");
    assert_eq!(run(dir.path(), config(), &[]).outcome, Outcome::Unknown);
}

#[test]
fn excluded_paths_are_not_checked() {
    let dir = clean_repo();
    write(
        dir.path(),
        "src/domain/legacy/old.ts",
        "import { pg } from '../../infrastructure/db';\n",
    );
    assert_eq!(run(dir.path(), config(), &[]).outcome, Outcome::Failed);
    assert_eq!(
        run(dir.path(), config(), &["src/domain/legacy/**"]).outcome,
        Outcome::Passed
    );
}

#[test]
fn invalid_configuration_is_an_error_not_a_pass() {
    let dir = clean_repo();
    let res = run(
        dir.path(),
        serde_json::json!({ "layers": {}, "allow": {} }),
        &[],
    );
    assert_eq!(res.outcome, Outcome::Error);
    let res = run(
        dir.path(),
        serde_json::json!({ "layers": { "a": "x/**" }, "allow": { "a": ["b"] } }),
        &[],
    );
    assert_eq!(res.outcome, Outcome::Error);
}

#[test]
fn gitignored_files_are_skipped() {
    let dir = clean_repo();
    write(dir.path(), ".gitignore", "src/domain/generated/\n");
    write(
        dir.path(),
        "src/domain/generated/x.ts",
        "import { pg } from '../../infrastructure/db';\n",
    );
    assert_eq!(run(dir.path(), config(), &[]).outcome, Outcome::Passed);
}
