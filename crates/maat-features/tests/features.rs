#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::Path;

use maat_domain::{Outcome, RuleId};
use maat_features::{FeatureStatus, status, verify};
use maat_protocol::{PROTOCOL_VERSION, VerifyRequest, VerifyResponse};

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn run(root: &Path) -> VerifyResponse {
    verify(&VerifyRequest {
        protocol: PROTOCOL_VERSION,
        rule: RuleId::new("features.anchors").unwrap(),
        config: serde_json::json!({}),
        root: root.to_string_lossy().into_owned(),
        exclude: vec![],
    })
}

fn messages(res: &VerifyResponse) -> Vec<String> {
    res.diagnostics.iter().map(|d| d.message.clone()).collect()
}

const PAY: &str = r#"
version = 1
id = "checkout.pay"
title = "Pay for an order"
owner = "team-payments"
risk = "high"
actors = ["customer"]
depends_on = ["cart.view"]
rules = ["architecture.layers"]

[anchors]
files = ["src/payments/**"]
tests = ["tests/payments/*.test.ts"]
contains = [{ path = "src/routes.ts", text = "/checkout/pay" }]
machines = ["machines/payment.json"]
"#;

const CART: &str = "version = 1\nid = \"cart.view\"\ntitle = \"View cart\"\n";

fn healthy() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, ".maat/features/checkout.pay.toml", PAY);
    write(root, ".maat/features/cart.view.toml", CART);
    write(root, "src/payments/pay.ts", "export const pay = 1;\n");
    write(
        root,
        "tests/payments/pay.test.ts",
        "test('pays', () => {});\n",
    );
    write(
        root,
        "src/routes.ts",
        "export const routes = ['/checkout/pay'];\n",
    );
    write(
        root,
        "machines/payment.json",
        "{\"id\":\"payment\",\"initial\":\"idle\",\"states\":{\"idle\":{\"type\":\"final\"}}}\n",
    );
    dir
}

#[test]
fn no_feature_directory_is_not_applicable() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(run(dir.path()).outcome, Outcome::NotApplicable);
}

#[test]
fn healthy_map_passes_and_reports_its_features() {
    let dir = healthy();
    let res = run(dir.path());
    assert_eq!(res.outcome, Outcome::Passed, "{:?}", messages(&res));
    let ids: Vec<&str> = res
        .scope
        .features
        .iter()
        .map(maat_domain::FeatureId::as_str)
        .collect();
    assert_eq!(ids, ["cart.view", "checkout.pay"]);
}

#[test]
fn every_kind_of_broken_anchor_fails() {
    let dir = healthy();
    let root = dir.path();
    std::fs::remove_dir_all(root.join("src/payments")).unwrap();
    write(root, "src/routes.ts", "export const routes = [];\n");
    write(root, "machines/payment.json", "{ not json");
    std::fs::remove_file(root.join("tests/payments/pay.test.ts")).unwrap();
    let res = run(root);
    assert_eq!(res.outcome, Outcome::Failed);
    let all = messages(&res).join("\n");
    assert!(
        all.contains("anchor files `src/payments/**` matches no file"),
        "{all}"
    );
    assert!(
        all.contains("anchor tests `tests/payments/*.test.ts` matches no file"),
        "{all}"
    );
    assert!(
        all.contains("expects `src/routes.ts` to contain \"/checkout/pay\""),
        "{all}"
    );
    assert!(
        all.contains("state machine `machines/payment.json` is not valid JSON"),
        "{all}"
    );
    write(
        root,
        "machines/payment.json",
        "{\"id\":\"payment\",\"initial\":\"idle\",\"states\":{\"idle\":{\"on\":{\"GO\":\"nowhere\"}}}}",
    );
    let all = messages(&run(root)).join("\n");
    assert!(
        all.contains("state machine `machines/payment.json` is invalid"),
        "{all}"
    );
    assert!(
        res.diagnostics
            .iter()
            .all(|d| d.location.as_ref().unwrap().path == ".maat/features/checkout.pay.toml")
    );
}

#[test]
fn ignored_files_do_not_satisfy_anchors() {
    let dir = healthy();
    write(dir.path(), ".gitignore", "src/payments/\n");
    let res = run(dir.path());
    assert_eq!(res.outcome, Outcome::Failed);
}

#[test]
fn anchors_cannot_escape_the_repository() {
    let dir = healthy();
    let pay = PAY.replace("path = \"src/routes.ts\"", "path = \"../../etc/passwd\"");
    write(dir.path(), ".maat/features/checkout.pay.toml", &pay);
    let res = run(dir.path());
    assert!(
        messages(&res)
            .iter()
            .any(|m| m.contains("anchor file `../../etc/passwd` does not exist"))
    );
}

#[test]
fn malformed_files_ids_and_dependencies_fail() {
    let dir = healthy();
    let root = dir.path();
    write(
        root,
        ".maat/features/broken.toml",
        "version = 1\nid = \"broken\"\n",
    );
    write(
        root,
        ".maat/features/wrong-name.toml",
        "version = 1\nid = \"other.id\"\ntitle = \"x\"\n",
    );
    write(
        root,
        ".maat/features/cart.view.toml",
        "version = 1\nid = \"cart.view\"\ntitle = \"View\"\ndepends_on = [\"missing.feature\"]\n",
    );
    let all = messages(&run(root)).join("\n");
    assert!(all.contains("invalid feature file"), "{all}");
    assert!(
        all.contains("must match its file name `wrong-name.toml`"),
        "{all}"
    );
    assert!(
        all.contains("depends on unknown feature `missing.feature`"),
        "{all}"
    );
}

#[test]
fn dependency_cycles_are_reported_once() {
    let dir = healthy();
    write(
        dir.path(),
        ".maat/features/cart.view.toml",
        "version = 1\nid = \"cart.view\"\ntitle = \"View\"\ndepends_on = [\"checkout.pay\"]\n",
    );
    let res = run(dir.path());
    let cycles: Vec<String> = messages(&res)
        .into_iter()
        .filter(|m| m.contains("dependency cycle"))
        .collect();
    assert_eq!(cycles.len(), 1, "{cycles:?}");
}

#[test]
fn status_reflects_anchors_and_rule_evidence() {
    let rule = |n: &str| RuleId::new(n).unwrap();
    let mut rules = BTreeMap::new();
    assert_eq!(status(0, &rules), FeatureStatus::Unverified);
    rules.insert(rule("a.b"), Some(Outcome::Passed));
    assert_eq!(status(0, &rules), FeatureStatus::Verified);
    assert_eq!(status(1, &rules), FeatureStatus::Broken);
    rules.insert(rule("c.d"), None);
    assert_eq!(status(0, &rules), FeatureStatus::Unverified);
    rules.insert(rule("e.f"), Some(Outcome::Failed));
    assert_eq!(status(0, &rules), FeatureStatus::Failing);
}

#[test]
fn changed_paths_map_to_the_features_they_touch() {
    let dir = healthy();
    let map = maat_features::load(dir.path(), maat_features::DEFAULT_DIR);
    let paths = vec![
        "src/payments/pay.ts".to_owned(),
        "./src/routes.ts".to_owned(),
        "README.md".to_owned(),
        ".maat/features/cart.view.toml".to_owned(),
    ];
    let touched = maat_features::touched_by(&map, &paths);
    let ids: Vec<&str> = touched.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["cart.view", "checkout.pay"]);
    let pay = &touched[1];
    let anchors: Vec<&str> = pay.matches.iter().map(|m| m.anchor.as_str()).collect();
    assert_eq!(anchors, ["src/payments/**", "src/routes.ts"]);
    assert_eq!(
        maat_features::touched_by(&map, &["docs/x.md".to_owned()]),
        Vec::new()
    );
}

#[test]
fn hidden_directories_count_but_git_internals_and_ignored_files_do_not() {
    let dir = healthy();
    let root = dir.path();
    write(root, ".github/workflows/ci.yml", "name: ci\n");
    write(root, ".git/HEAD", "ref: refs/heads/main\n");
    write(
        root,
        ".maat/features/cart.view.toml",
        "version = 1\nid = \"cart.view\"\ntitle = \"View\"\n[anchors]\nfiles = [\".github/workflows/*.yml\"]\n",
    );
    assert_eq!(
        run(root).outcome,
        Outcome::Passed,
        "{:?}",
        messages(&run(root))
    );
    write(
        root,
        ".maat/features/cart.view.toml",
        "version = 1\nid = \"cart.view\"\ntitle = \"View\"\n[anchors]\nfiles = [\".git/HEAD\"]\n",
    );
    assert_eq!(run(root).outcome, Outcome::Failed);
}
