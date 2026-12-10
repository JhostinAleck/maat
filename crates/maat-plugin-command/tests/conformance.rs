#![allow(clippy::unwrap_used, clippy::panic, clippy::needless_pass_by_value)]

use maat_domain::{Assurance, Outcome, RuleId};
use maat_plugin_command::conformance::{event_matches, verify};
use maat_protocol::{PROTOCOL_VERSION, VerifyRequest, VerifyResponse};
use serde_json::{Value, json};

const MACHINE: &str = r##"{
  "id": "order",
  "initial": "cart",
  "states": {
    "cart": { "on": { "CHECKOUT": "payment" } },
    "payment": { "initial": "pending", "states": { "pending": { "on": { "PAY": "#order.paid" } } } },
    "paid": { "on": { "SHIP": "shipped" } },
    "shipped": { "type": "final" }
  }
}"##;

const WRITER: &str = r#"import { mkdirSync, writeFileSync } from "node:fs";
const dir = process.env.MAAT_TRACE_DIR;
if (!dir || !process.env.MAAT_BIN) process.exit(3);
mkdirSync(dir, { recursive: true });
const steps = JSON.parse(process.argv[2]);
if (steps.length > 0) writeFileSync(`${dir}/0-t.jsonl`, steps.map((s) => JSON.stringify(s)).join("\n") + "\nnot json\n");
process.exit(process.argv[3] === "fail" ? 1 : 0);
"#;

fn step(from: &str, event: &str, to: &str) -> Value {
    json!({ "machine": "order", "from": from, "event": event, "to": to })
}

fn run(dir: &tempfile::TempDir, steps: Value, extra: Value) -> VerifyResponse {
    let mut config = json!({
        "machine": "machines/order.json",
        "run": ["node", "writer.mjs", steps.to_string()],
    });
    for (k, v) in extra.as_object().unwrap() {
        config[k] = v.clone();
    }
    verify(&VerifyRequest {
        protocol: PROTOCOL_VERSION,
        rule: RuleId::new("conformance.order").unwrap(),
        config,
        root: dir.path().to_string_lossy().into_owned(),
        exclude: vec![],
    })
}

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("machines")).unwrap();
    std::fs::write(dir.path().join("machines/order.json"), MACHINE).unwrap();
    std::fs::write(dir.path().join("writer.mjs"), WRITER).unwrap();
    dir
}

fn messages(res: &VerifyResponse) -> String {
    res.diagnostics
        .iter()
        .map(|d| d.message.clone())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn conforming_runs_pass_and_report_coverage() {
    let dir = repo();
    let steps = json!([
        step("cart", "CHECKOUT", "payment.pending"),
        step("payment.pending", "PAY", "paid")
    ]);
    let res = run(&dir, steps, json!({}));
    assert_eq!(res.outcome, Outcome::Passed, "{}", messages(&res));
    assert_eq!(res.assurance, Assurance::Tested);
    let all = messages(&res);
    assert!(all.contains("exercised 2/3 transitions"), "{all}");
    assert!(
        all.contains("not exercised: paid --SHIP--> shipped"),
        "{all}"
    );
    assert!(
        all.contains("1 malformed trace lines were ignored"),
        "{all}"
    );
}

#[test]
fn a_transition_the_model_forbids_fails() {
    let dir = repo();
    let res = run(&dir, json!([step("cart", "SHIP", "shipped")]), json!({}));
    assert_eq!(res.outcome, Outcome::Failed);
    assert!(messages(&res).contains("went from `cart` to `shipped` on `SHIP`"));
}

#[test]
fn coverage_below_the_minimum_fails() {
    let dir = repo();
    let res = run(
        &dir,
        json!([step("cart", "CHECKOUT", "payment.pending")]),
        json!({ "min_coverage": 1.0 }),
    );
    assert_eq!(res.outcome, Outcome::Failed);
    assert!(messages(&res).contains("below the required 100%"));
}

#[test]
fn no_recorded_transitions_is_inconclusive_and_runs_do_not_leak() {
    let dir = repo();
    let first = run(
        &dir,
        json!([step("cart", "CHECKOUT", "payment.pending")]),
        json!({}),
    );
    assert_eq!(first.outcome, Outcome::Passed);
    let second = run(&dir, json!([]), json!({}));
    assert_eq!(
        second.outcome,
        Outcome::Unknown,
        "a new run must not see old traces"
    );
    assert!(messages(&second).contains("wire maatInspector"));
}

#[test]
fn failing_tests_fail_the_rule() {
    let dir = repo();
    let config = json!({ "run": ["node", "writer.mjs", "[]", "fail"] });
    let res = run(&dir, json!([]), config);
    assert_eq!(res.outcome, Outcome::Failed);
    assert!(messages(&res).contains("exited with code 1"));
}

#[test]
fn an_invalid_model_or_escaping_paths_never_pass() {
    let dir = repo();
    std::fs::write(
        dir.path().join("machines/order.json"),
        r#"{"id":"o","initial":"a","states":{"a":{"on":{"X":"nowhere"}}}}"#,
    )
    .unwrap();
    assert_eq!(run(&dir, json!([]), json!({})).outcome, Outcome::Failed);
    assert_eq!(
        run(&dir, json!([]), json!({ "machine": "../x.json" })).outcome,
        Outcome::Error
    );
    assert_eq!(
        run(&dir, json!([]), json!({ "cwd": "../.." })).outcome,
        Outcome::Error
    );
}

#[test]
fn xstate_event_names_map_to_model_events() {
    assert!(event_matches(
        "invoke.done:charge",
        "xstate.done.actor.charge"
    ));
    assert!(event_matches(
        "invoke.error:charge",
        "xstate.error.actor.0.order.paying"
    ));
    assert!(event_matches(
        "after:1000",
        "xstate.after.1000.order.waiting"
    ));
    assert!(!event_matches(
        "after:500",
        "xstate.after.1000.order.waiting"
    ));
    assert!(event_matches("done", "xstate.done.state.order.editor"));
    assert!(event_matches("PAY", "PAY"));
    assert!(!event_matches("PAY", "SHIP"));
}

const PLAYER: &str = r#"{
  "id": "player",
  "initial": "stopped",
  "states": {
    "stopped": { "on": { "PLAY": "playing" } },
    "playing": {
      "initial": "normal",
      "on": { "PAUSE": "paused" },
      "states": { "normal": { "on": { "FAST": "fast" } }, "fast": { "on": { "NORMAL": "normal" } }, "hist": { "type": "history" } }
    },
    "paused": { "on": { "RESUME": "playing.hist" } }
  }
}"#;

fn player_step(from: &str, event: &str, to: &str) -> Value {
    json!({ "machine": "player", "from": from, "event": event, "to": to, "session": "s1" })
}

#[test]
fn history_is_checked_along_the_whole_run_not_step_by_step() {
    let dir = repo();
    std::fs::write(dir.path().join("machines/order.json"), PLAYER).unwrap();
    let faithful = json!([
        player_step("stopped", "PLAY", "playing.normal"),
        player_step("playing.normal", "FAST", "playing.fast"),
        player_step("playing.fast", "PAUSE", "paused"),
        player_step("paused", "RESUME", "playing.fast"),
    ]);
    let res = run(&dir, faithful, json!({}));
    assert_eq!(res.outcome, Outcome::Passed, "{}", messages(&res));

    let forgetful = json!([
        player_step("stopped", "PLAY", "playing.normal"),
        player_step("playing.normal", "FAST", "playing.fast"),
        player_step("playing.fast", "PAUSE", "paused"),
        player_step("paused", "RESUME", "playing.normal"),
    ]);
    let res = run(&dir, forgetful, json!({}));
    assert_eq!(
        res.outcome,
        Outcome::Failed,
        "resuming into `normal` after recording `fast` diverges"
    );
    assert!(messages(&res).contains("went from `paused` to `playing.normal` on `RESUME`"));
}

fn otel_event(session: &str, at: u64, from: &str, event: &str, to: &str) -> Value {
    let attr = |k: &str, v: &str| json!({ "key": k, "value": { "stringValue": v } });
    json!({
        "timeUnixNano": at.to_string(),
        "name": "maat.transition",
        "attributes": [attr("maat.machine", "order"), attr("maat.from", from), attr("maat.event", event), attr("maat.to", to), attr("maat.session", session)]
    })
}

fn otlp(events: Vec<Value>) -> Value {
    json!({ "resourceSpans": [{
        "resource": { "attributes": [{ "key": "service.name", "value": { "stringValue": "shop" } }] },
        "scopeSpans": [{ "scope": { "name": "shop" }, "spans": [{
            "traceId": "5b8efff798038103d269b633813fc60c", "spanId": "eee19b7ec3c1b174", "name": "checkout",
            "events": events
        }]}]
    }]})
}

fn telemetry(dir: &tempfile::TempDir, files: &[(&str, String)], entries: Value) -> VerifyResponse {
    std::fs::create_dir_all(dir.path().join("telemetry")).unwrap();
    for (name, text) in files {
        std::fs::write(dir.path().join("telemetry").join(name), text).unwrap();
    }
    verify(&VerifyRequest {
        protocol: PROTOCOL_VERSION,
        rule: RuleId::new("conformance.production").unwrap(),
        config: json!({ "machine": "machines/order.json", "otlp": entries }),
        root: dir.path().to_string_lossy().into_owned(),
        exclude: vec![],
    })
}

#[test]
fn exported_telemetry_is_checked_as_runtime_observation() {
    let dir = repo();
    let interleaved = otlp(vec![
        otel_event("b", 30, "payment.pending", "PAY", "paid"),
        otel_event("a", 10, "cart", "CHECKOUT", "payment.pending"),
        otel_event("b", 20, "cart", "CHECKOUT", "payment.pending"),
        otel_event("a", 40, "payment.pending", "PAY", "paid"),
    ]);
    let later = otlp(vec![otel_event("a", 50, "paid", "SHIP", "shipped")]);
    let jsonl = format!("{interleaved}\n{later}\n");
    let res = telemetry(
        &dir,
        &[("export.jsonl", jsonl), ("readme.md", "x".into())],
        json!(["telemetry"]),
    );
    assert_eq!(
        (res.outcome, res.assurance),
        (Outcome::Passed, Assurance::RuntimeObserved),
        "{}",
        messages(&res)
    );
    assert!(
        messages(&res).contains("the running app exercised 3/3 transitions"),
        "{}",
        messages(&res)
    );
    assert_eq!(
        res.scope.paths,
        ["machines/order.json", "telemetry/export.jsonl"]
    );
    assert!(
        res.scope
            .assumptions
            .iter()
            .any(|a| a.contains("exported telemetry"))
    );
}

#[test]
fn telemetry_showing_a_forbidden_transition_fails() {
    let dir = repo();
    let shortcut = otlp(vec![otel_event("a", 1, "cart", "SHIP", "shipped")]);
    let res = telemetry(
        &dir,
        &[("t.json", shortcut.to_string())],
        json!(["telemetry/t.json"]),
    );
    assert_eq!(res.outcome, Outcome::Failed);
    assert!(
        messages(&res).contains("went from `cart` to `shipped` on `SHIP`"),
        "{}",
        messages(&res)
    );
}

#[test]
fn telemetry_without_transitions_or_with_bad_paths_never_passes() {
    let dir = repo();
    let other = json!({ "resourceSpans": [{ "scopeSpans": [{ "spans": [{ "traceId": "x", "events": [{ "name": "exception" }, { "name": "maat.transition", "attributes": [] }] }] }] }] });
    let res = telemetry(&dir, &[("t.json", other.to_string())], json!(["telemetry"]));
    assert_eq!(res.outcome, Outcome::Unknown);
    assert!(messages(&res).contains("1 malformed"), "{}", messages(&res));
    assert!(messages(&res).contains("spanSink"), "{}", messages(&res));
    assert_eq!(
        telemetry(&dir, &[], json!(["../outside"])).outcome,
        Outcome::Error
    );
    assert_eq!(
        telemetry(&dir, &[], json!(["telemetry/missing.json"])).outcome,
        Outcome::Error
    );
    let both = verify(&VerifyRequest {
        protocol: PROTOCOL_VERSION,
        rule: RuleId::new("conformance.production").unwrap(),
        config: json!({ "machine": "machines/order.json", "otlp": ["telemetry"], "run": ["true"] }),
        root: dir.path().to_string_lossy().into_owned(),
        exclude: vec![],
    });
    assert_eq!(both.outcome, Outcome::Error);
}
