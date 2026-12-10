#![allow(clippy::unwrap_used, clippy::panic, clippy::needless_pass_by_value)]

use maat_domain::{Outcome, RuleId};
use maat_machines::{FindingKind, PassThrough, Properties, Report, analyze, test_paths, verify};
use maat_protocol::{PROTOCOL_VERSION, VerifyRequest};
use proptest::prelude::*;
use serde_json::{Value, json};

fn order() -> Value {
    json!({
        "id": "order",
        "initial": "cart",
        "states": {
            "cart": { "on": { "CHECKOUT": "payment" } },
            "payment": {
                "initial": "pending",
                "on": { "CANCEL": "#order.cancelled" },
                "states": {
                    "pending": { "invoke": { "src": "charge", "onDone": "#order.paid", "onError": "failed" } },
                    "failed": { "on": { "RETRY": "pending" } }
                }
            },
            "paid": { "on": { "SHIP": { "target": "shipped", "guard": "inStock" } } },
            "shipped": { "after": { "86400000": "delivered" } },
            "delivered": { "type": "final" },
            "cancelled": { "type": "final" }
        }
    })
}

fn kinds(report: &Report) -> Vec<FindingKind> {
    report.findings.iter().map(|f| f.kind).collect()
}

fn has_edge(report: &Report, from: &str, event: &str, to: &str) -> bool {
    report
        .edges
        .iter()
        .any(|e| e.from == from && e.event == event && e.to == to)
}

#[test]
fn a_well_formed_machine_with_satisfied_properties_is_clean() {
    let props = Properties {
        forbidden: vec![],
        must_reach: vec!["delivered".into(), "cancelled".into()],
        must_pass_through: vec![PassThrough {
            to: "shipped".into(),
            via: "paid".into(),
        }],
    };
    let report = analyze(&order(), &props);
    assert!(report.is_clean(), "{:#?}", report.findings);
    assert_eq!(report.initial.as_deref(), Some("cart"));
    assert!(
        has_edge(&report, "payment.failed", "CANCEL", "cancelled"),
        "ancestor transitions apply to descendants"
    );
    assert!(has_edge(
        &report,
        "payment.pending",
        "invoke.done:charge",
        "paid"
    ));
    assert!(has_edge(
        &report,
        "payment.pending",
        "invoke.error:charge",
        "payment.failed"
    ));
    assert!(has_edge(&report, "shipped", "after:86400000", "delivered"));
    let ship = report.edges.iter().find(|e| e.event == "SHIP").unwrap();
    assert_eq!(ship.guard.as_deref(), Some("inStock"));
}

#[test]
fn an_unguarded_child_transition_shadows_its_ancestor_but_a_guarded_one_does_not() {
    let mut m = order();
    m["states"]["payment"]["states"]["pending"]["on"] = json!({ "CANCEL": "#order.cart" });
    let report = analyze(&m, &Properties::default());
    assert!(has_edge(&report, "payment.pending", "CANCEL", "cart"));
    assert!(!has_edge(&report, "payment.pending", "CANCEL", "cancelled"));

    m["states"]["payment"]["states"]["pending"]["on"] =
        json!({ "CANCEL": { "target": "#order.cart", "guard": "canUndo" } });
    let report = analyze(&m, &Properties::default());
    assert!(has_edge(&report, "payment.pending", "CANCEL", "cart"));
    assert!(has_edge(&report, "payment.pending", "CANCEL", "cancelled"));
}

#[test]
fn bypassing_a_required_state_yields_a_counterexample() {
    let mut m = order();
    m["states"]["cart"]["on"]["EXPRESS"] = json!("shipped");
    let props = Properties {
        must_pass_through: vec![PassThrough {
            to: "shipped".into(),
            via: "paid".into(),
        }],
        ..Properties::default()
    };
    let report = analyze(&m, &props);
    let bypass = report
        .findings
        .iter()
        .find(|f| f.kind == FindingKind::Bypass)
        .unwrap();
    let events: Vec<&str> = bypass
        .counterexample
        .iter()
        .map(|e| e.event.as_str())
        .collect();
    assert_eq!(events, ["EXPRESS"]);
}

#[test]
fn reaching_a_forbidden_state_reports_the_path_and_its_guards() {
    let props = Properties {
        forbidden: vec!["shipped".into()],
        ..Properties::default()
    };
    let report = analyze(&order(), &props);
    let hit = report
        .findings
        .iter()
        .find(|f| f.kind == FindingKind::Forbidden)
        .unwrap();
    let events: Vec<&str> = hit
        .counterexample
        .iter()
        .map(|e| e.event.as_str())
        .collect();
    assert_eq!(events, ["CHECKOUT", "invoke.done:charge", "SHIP"]);
    assert!(hit.message.contains("[inStock]"), "{}", hit.message);
}

#[test]
fn unreachable_states_and_dead_ends_are_reported() {
    let mut m = order();
    m["states"]["limbo"] = json!({});
    m["states"]["cart"]["on"]["HOLD"] = json!("stuck");
    m["states"]["stuck"] = json!({});
    let report = analyze(&m, &Properties::default());
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.kind == FindingKind::Unreachable && f.state == "limbo")
    );
    let dead = report
        .findings
        .iter()
        .find(|f| f.kind == FindingKind::DeadEnd)
        .unwrap();
    assert_eq!(dead.state, "stuck");
    assert_eq!(dead.counterexample.len(), 1);
}

#[test]
fn invalid_definitions_and_properties_are_errors() {
    let mut m = order();
    m["states"]["cart"]["on"]["X"] = json!("nowhere");
    assert!(kinds(&analyze(&m, &Properties::default())).contains(&FindingKind::Invalid));

    let root_relative = json!({ "id": "m", "initial": "a", "on": { "GO": "b" }, "states": { "a": {}, "b": { "type": "final" } } });
    let report = analyze(&root_relative, &Properties::default());
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.message.contains("did you mean `.b`")),
        "{:#?}",
        report.findings
    );

    let missing_initial = json!({ "id": "m", "states": { "a": {} } });
    assert!(
        kinds(&analyze(&missing_initial, &Properties::default())).contains(&FindingKind::Invalid)
    );

    let unknown_property = Properties {
        forbidden: vec!["ghost".into()],
        ..Properties::default()
    };
    assert!(kinds(&analyze(&order(), &unknown_property)).contains(&FindingKind::Invalid));
}

fn document() -> Value {
    json!({
        "id": "doc",
        "initial": "editor",
        "states": {
            "editor": {
                "type": "parallel",
                "on": { "CANCEL": "cancelled" },
                "onDone": "published",
                "states": {
                    "form": {
                        "initial": "editing",
                        "states": {
                            "editing": { "on": { "VALIDATE": "valid" } },
                            "valid": {
                                "on": {
                                    "SUBMIT": { "target": "submitting", "guard": "uploadDone" },
                                    "RESTART_UPLOAD": "#doc.editor.upload.idle"
                                }
                            },
                            "submitting": { "on": { "OK": "submitted" } },
                            "submitted": { "type": "final" }
                        }
                    },
                    "upload": {
                        "initial": "idle",
                        "states": {
                            "idle": { "on": { "UPLOAD": "uploading" } },
                            "uploading": { "on": { "OK": "uploaded" } },
                            "uploaded": { "type": "final" }
                        }
                    }
                }
            },
            "published": { "type": "final" },
            "cancelled": { "type": "final" }
        }
    })
}

const START: &str = "editor.form.editing | editor.upload.idle";

#[test]
fn parallel_regions_form_configurations_and_move_independently() {
    let report = analyze(&document(), &Properties::default());
    assert!(report.is_clean(), "{:#?}", report.findings);
    assert_eq!(report.initial.as_deref(), Some(START));
    assert!(has_edge(
        &report,
        START,
        "UPLOAD",
        "editor.form.editing | editor.upload.uploading"
    ));
    assert!(has_edge(
        &report,
        START,
        "VALIDATE",
        "editor.form.valid | editor.upload.idle"
    ));
    assert!(
        has_edge(&report, START, "CANCEL", "cancelled"),
        "a parent transition exits every region"
    );
}

#[test]
fn one_event_moves_every_region_that_handles_it() {
    let report = analyze(&document(), &Properties::default());
    assert!(has_edge(
        &report,
        "editor.form.submitting | editor.upload.uploading",
        "OK",
        "editor.form.submitted | editor.upload.uploaded"
    ));
    assert!(has_edge(
        &report,
        "editor.form.submitted | editor.upload.uploaded",
        "done",
        "published"
    ));
    assert!(report.finals.contains(&"published".to_owned()));
}

#[test]
fn a_cross_region_transition_reenters_the_other_regions() {
    let report = analyze(&document(), &Properties::default());
    assert!(has_edge(
        &report,
        "editor.form.valid | editor.upload.uploading",
        "RESTART_UPLOAD",
        START
    ));
}

#[test]
fn forbidden_combinations_of_parallel_states_yield_counterexamples() {
    let props = Properties {
        forbidden: vec!["editor.form.submitting & editor.upload.uploading".into()],
        ..Properties::default()
    };
    let report = analyze(&document(), &props);
    let hit = report
        .findings
        .iter()
        .find(|f| f.kind == FindingKind::Forbidden)
        .unwrap();
    assert_eq!(
        hit.state,
        "editor.form.submitting | editor.upload.uploading"
    );
    assert!(hit.message.contains("[uploadDone]"), "{}", hit.message);
    let props = Properties {
        forbidden: vec!["editor.form.submitted & editor.upload.idle".into()],
        ..Properties::default()
    };
    let hit = analyze(&document(), &props)
        .findings
        .into_iter()
        .find(|f| f.kind == FindingKind::Forbidden);
    assert!(hit.is_some());
    let props = Properties {
        forbidden: vec!["editor.form.editing & editor.upload.ghost".into()],
        ..Properties::default()
    };
    assert!(kinds(&analyze(&document(), &props)).contains(&FindingKind::Invalid));
}

fn player() -> Value {
    json!({
        "id": "player",
        "initial": "stopped",
        "states": {
            "stopped": { "on": { "PLAY": "playing", "RESUME_COLD": "playing.hist", "RESUME_FAST": "playing.fastHist" } },
            "playing": {
                "initial": "normal",
                "on": { "PAUSE": "paused" },
                "states": {
                    "normal": { "on": { "FAST": "fast" } },
                    "fast": { "initial": "x1", "on": { "NORMAL": "normal" }, "states": { "x1": { "on": { "X": "x2" } }, "x2": {} } },
                    "hist": { "type": "history" },
                    "deep": { "type": "history", "history": "deep" },
                    "fastHist": { "type": "history", "target": "fast" }
                }
            },
            "paused": { "on": { "RESUME": "playing.hist", "RESUME_DEEP": "playing.deep", "STOP": "stopped" } }
        }
    })
}

fn moves(report: &Report, from_active: &str, memory: &str, event: &str, to_active: &str) -> bool {
    report.edges.iter().any(|e| {
        maat_machines::active_part(&e.from) == from_active
            && e.from.contains(memory)
            && e.event == event
            && maat_machines::active_part(&e.to) == to_active
    })
}

#[test]
fn shallow_history_restores_the_child_and_enters_its_initial_state() {
    let report = analyze(&player(), &Properties::default());
    assert!(report.is_clean(), "{:#?}", report.findings);
    assert!(moves(
        &report,
        "paused",
        "playing.hist=playing.fast",
        "RESUME",
        "playing.fast.x1"
    ));
    assert!(moves(
        &report,
        "paused",
        "playing.hist=playing.normal",
        "RESUME",
        "playing.normal"
    ));
    assert!(!moves(
        &report,
        "paused",
        "playing.hist=playing.normal",
        "RESUME",
        "playing.fast.x1"
    ));
}

#[test]
fn deep_history_restores_the_exact_atomic_state() {
    let report = analyze(&player(), &Properties::default());
    assert!(moves(
        &report,
        "paused",
        "playing.deep=playing.fast.x2",
        "RESUME_DEEP",
        "playing.fast.x2"
    ));
    assert!(moves(
        &report,
        "paused",
        "playing.deep=playing.fast.x1",
        "RESUME_DEEP",
        "playing.fast.x1"
    ));
}

#[test]
fn without_recorded_history_the_default_applies() {
    let report = analyze(&player(), &Properties::default());
    assert!(
        moves(&report, "stopped", "", "RESUME_COLD", "playing.normal"),
        "falls back to the parent's initial"
    );
    assert!(
        moves(&report, "stopped", "", "RESUME_FAST", "playing.fast.x1"),
        "uses the history node's target"
    );
    assert_eq!(report.initial.as_deref(), Some("stopped"));
}

#[test]
fn properties_and_paths_ignore_the_recorded_history_in_names() {
    let props = Properties {
        forbidden: vec!["playing.fast.x2".into()],
        ..Properties::default()
    };
    let report = analyze(&player(), &props);
    let hit = report
        .findings
        .iter()
        .find(|f| f.kind == FindingKind::Forbidden)
        .unwrap();
    assert_eq!(maat_machines::active_part(&hit.state), "playing.fast.x2");
    for path in test_paths(&player()).unwrap() {
        assert_eq!(replay(&report, &path.steps), Some(path.covers.to.clone()));
    }
}

fn huge() -> Value {
    let regions: serde_json::Map<String, Value> = (0..5)
        .map(|r| {
            let states: serde_json::Map<String, Value> = (0..7)
                .map(|i| {
                    (
                        format!("s{i}"),
                        json!({ "on": { format!("E{r}"): format!("s{}", (i + 1) % 7) } }),
                    )
                })
                .collect();
            (
                format!("r{r}"),
                json!({ "initial": "s0", "states": states }),
            )
        })
        .collect();
    json!({ "id": "huge", "type": "parallel", "states": regions })
}

#[test]
fn state_spaces_beyond_the_bound_are_unsupported_never_passed() {
    let report = analyze(&huge(), &Properties::default());
    assert!(kinds(&report).contains(&FindingKind::Unsupported));
    assert!(!report.is_clean());
}

fn plugin(dir: &std::path::Path, config: Value) -> maat_protocol::VerifyResponse {
    verify(&VerifyRequest {
        protocol: PROTOCOL_VERSION,
        rule: RuleId::new("machines.order").unwrap(),
        config,
        root: dir.to_string_lossy().into_owned(),
        exclude: vec![],
    })
}

#[test]
fn the_plugin_reports_outcomes_and_its_assumptions() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("machines")).unwrap();
    std::fs::write(dir.path().join("machines/order.json"), order().to_string()).unwrap();
    std::fs::write(dir.path().join("machines/hist.json"), huge().to_string()).unwrap();

    let ok = plugin(
        dir.path(),
        json!({ "machine": "machines/order.json", "must_reach": ["delivered"] }),
    );
    assert_eq!(ok.outcome, Outcome::Passed, "{:#?}", ok.diagnostics);
    assert!(ok.scope.assumptions.iter().any(|a| a.contains("guards")));

    let bad = plugin(
        dir.path(),
        json!({ "machine": "machines/order.json", "forbidden": ["shipped"] }),
    );
    assert_eq!(bad.outcome, Outcome::Failed);
    assert_eq!(bad.scope.paths, ["machines/order.json"]);
    assert!(
        bad.diagnostics[0]
            .help
            .as_ref()
            .is_some_and(|h| h.contains("forbidden") || h.contains("Forbidden")),
        "{:?}",
        bad.diagnostics[0].help
    );
    assert!(bad.diagnostics[0].message.contains("CHECKOUT"));

    assert_eq!(
        plugin(dir.path(), json!({ "machine": "machines/hist.json" })).outcome,
        Outcome::Unknown
    );
    assert_eq!(
        plugin(dir.path(), json!({ "machine": "../escape.json" })).outcome,
        Outcome::Error
    );
    assert_eq!(
        plugin(dir.path(), json!({ "machine": "machines/missing.json" })).outcome,
        Outcome::Failed
    );
    assert_eq!(
        plugin(
            dir.path(),
            json!({ "machine": "machines/order.json", "typo": 1 })
        )
        .outcome,
        Outcome::Error
    );
}

#[test]
fn test_paths_cover_every_transition() {
    let paths = test_paths(&order()).unwrap();
    let report = analyze(&order(), &Properties::default());
    for edge in &report.edges {
        assert!(
            paths
                .iter()
                .any(|p| &p.covers == edge && p.steps.last() == Some(edge)),
            "uncovered {edge:?}"
        );
    }
}

fn flat_machine() -> impl Strategy<Value = Value> {
    (
        2usize..7,
        prop::collection::vec((0usize..7, 0usize..4, 0usize..7, any::<bool>()), 0..14),
        prop::collection::vec(any::<bool>(), 7),
    )
        .prop_map(|(n, edges, finals)| {
            let mut states = serde_json::Map::new();
            for (i, is_final) in finals.iter().enumerate().take(n) {
                let mut on = serde_json::Map::new();
                for (from, event, to, guarded) in &edges {
                    if from % n == i {
                        let target = format!("s{}", to % n);
                        let value = if *guarded {
                            json!({ "target": target, "guard": "g" })
                        } else {
                            json!(target)
                        };
                        on.entry(format!("E{event}")).or_insert(value);
                    }
                }
                let mut state = serde_json::Map::new();
                if *is_final && on.is_empty() {
                    state.insert("type".into(), json!("final"));
                } else if !on.is_empty() {
                    state.insert("on".into(), Value::Object(on));
                }
                states.insert(format!("s{i}"), Value::Object(state));
            }
            json!({ "id": "m", "initial": "s0", "states": states })
        })
}

fn replay(report: &Report, steps: &[maat_machines::Edge]) -> Option<String> {
    let mut state = report.initial.clone()?;
    for step in steps {
        if step.from != state || !report.edges.contains(step) {
            return None;
        }
        state.clone_from(&step.to);
    }
    Some(state)
}

proptest! {
    #[test]
    fn test_paths_and_counterexamples_replay_on_the_graph(m in flat_machine(), forbidden in 0usize..7) {
        let report = analyze(&m, &Properties::default());
        let paths = test_paths(&m).unwrap();
        for path in &paths {
            prop_assert_eq!(replay(&report, &path.steps), Some(path.covers.to.clone()));
        }
        let target = format!("s{}", forbidden % report.states.len());
        let props = Properties { forbidden: vec![target.clone()], ..Properties::default() };
        let checked = analyze(&m, &props);
        for finding in checked.findings.iter().filter(|f| f.kind == FindingKind::Forbidden) {
            prop_assert_eq!(replay(&checked, &finding.counterexample), Some(target.clone()));
        }
        let reachable = paths.iter().any(|p| p.covers.to == target) || target == "s0";
        let flagged = checked.findings.iter().any(|f| f.kind == FindingKind::Forbidden);
        prop_assert_eq!(reachable, flagged);
    }
}

fn region(flat: &Value) -> Value {
    json!({ "initial": "s0", "states": flat["states"].clone() })
}

proptest! {
    #[test]
    fn parallel_configurations_hold_one_state_per_region(a in flat_machine(), b in flat_machine()) {
        let m = json!({ "id": "p", "type": "parallel", "states": { "left": region(&a), "right": region(&b) } });
        let report = analyze(&m, &Properties::default());
        prop_assert!(report.findings.iter().all(|f| f.kind != FindingKind::Invalid), "{:#?}", report.findings);
        let reachable: std::collections::BTreeSet<&String> = report.edges.iter().flat_map(|e| [&e.from, &e.to]).collect();
        for configuration in reachable {
            let leaves: Vec<&str> = configuration.split(" | ").collect();
            prop_assert_eq!(leaves.iter().filter(|l| l.starts_with("left.")).count(), 1, "{}", configuration);
            prop_assert_eq!(leaves.iter().filter(|l| l.starts_with("right.")).count(), 1, "{}", configuration);
        }
        for path in &test_paths(&m).unwrap() {
            prop_assert_eq!(replay(&report, &path.steps), Some(path.covers.to.clone()));
        }
    }
}

#[test]
fn transient_configurations_take_no_external_events() {
    let machine = json!({
        "id": "t",
        "initial": "a",
        "states": {
            "a": { "on": { "GO": "b" } },
            "b": { "always": "c", "on": { "SKIP": "d" } },
            "c": { "always": { "target": "a", "guard": "flaky" }, "on": { "STAY": "d" } },
            "d": { "type": "final" }
        }
    });
    let report = analyze(&machine, &Properties::default());
    assert!(has_edge(&report, "b", "always", "c"));
    assert!(!has_edge(&report, "b", "SKIP", "d"), "{:?}", report.edges);
    assert!(has_edge(&report, "c", "STAY", "d"));
}

fn guarded_regions(n: usize) -> Value {
    let regions: serde_json::Map<String, Value> = (0..n)
        .map(|r| {
            (
                format!("r{r}"),
                json!({
                    "initial": "s",
                    "states": {
                        "s": { "on": { "GO": { "target": "t", "guard": "maybe" } } },
                        "t": {}
                    }
                }),
            )
        })
        .collect();
    json!({ "id": "wide", "type": "parallel", "states": regions })
}

#[test]
fn simultaneous_choices_are_bounded_exactly_at_the_limit() {
    let at_limit = analyze(&guarded_regions(9), &Properties::default());
    assert!(!kinds(&at_limit).contains(&FindingKind::Unsupported));
    let over = analyze(&guarded_regions(10), &Properties::default());
    assert!(kinds(&over).contains(&FindingKind::Unsupported));
}

#[test]
fn an_invalid_region_or_history_default_stops_the_analysis() {
    let broken_region = json!({
        "id": "p",
        "type": "parallel",
        "states": {
            "ok": { "initial": "x", "states": { "x": {} } },
            "broken": { "states": { "y": {} } }
        }
    });
    let broken_history = json!({
        "id": "h",
        "initial": "back",
        "states": {
            "back": { "type": "history", "target": "both" },
            "both": {
                "type": "parallel",
                "states": {
                    "ok": { "initial": "x", "states": { "x": {} } },
                    "broken": { "states": { "y": {} } }
                }
            }
        }
    });
    for machine in [broken_region, broken_history] {
        let report = analyze(&machine, &Properties::default());
        assert!(kinds(&report).contains(&FindingKind::Invalid), "{machine}");
        assert!(report.states.is_empty(), "{machine}: {:?}", report.states);
        assert_eq!(report.edges, []);
    }
}

#[test]
fn unreachable_states_keep_whether_they_are_final() {
    let report = analyze(
        &json!({
            "id": "u",
            "initial": "a",
            "states": {
                "a": { "on": { "GO": "done" } },
                "done": { "type": "final" },
                "ghost": { "type": "final" },
                "lost": {}
            }
        }),
        &Properties::default(),
    );
    assert_eq!(report.finals, ["done", "ghost"]);
}

#[test]
fn unknown_state_types_are_reported() {
    let report = analyze(
        &json!({ "id": "x", "initial": "a", "states": { "a": { "type": "weird" } } }),
        &Properties::default(),
    );
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.kind == FindingKind::Invalid && f.message.contains("weird")),
        "{:?}",
        report.findings
    );
}

#[test]
fn machines_export_to_tla_with_forbidden_states_as_an_invariant() {
    let props = Properties {
        forbidden: vec!["shipped".into()],
        ..Properties::default()
    };
    let export = maat_machines::to_tla(&order(), &props).unwrap();
    assert_eq!(export.module, "Maat_order");
    assert!(export.spec.starts_with("---- MODULE Maat_order ----\n"));
    assert!(export.spec.ends_with("====\n"));
    assert!(export.spec.contains("Init == state = \"cart\"\n"));
    assert!(
        export
            .spec
            .contains("    \\/ Step(\"cart\", \"CHECKOUT\", \"payment.pending\")\n")
    );
    assert!(
        export
            .spec
            .contains("Allowed == state \\notin {\"shipped\"}\n")
    );
    assert!(
        export
            .spec
            .contains("Finals == {\"cancelled\", \"delivered\"}")
    );
    assert_eq!(
        export.config,
        "SPECIFICATION Spec\nINVARIANTS TypeOK Allowed\nCHECK_DEADLOCK TRUE\n"
    );
    assert_eq!(
        export.states,
        analyze(&order(), &Properties::default()).states.len()
    );

    let odd = json!({ "id": "my-app v2", "initial": "a\"b", "states": { "a\"b": { "on": { "GO": "c" } }, "c": { "type": "final" } } });
    let export = maat_machines::to_tla(&odd, &Properties::default()).unwrap();
    assert_eq!(export.module, "Maat_my_app_v2");
    assert!(
        export.spec.contains("Init == state = \"a\\\"b\""),
        "{}",
        export.spec
    );

    let invalid =
        json!({ "id": "x", "initial": "a", "states": { "a": { "on": { "GO": "nowhere" } } } });
    let error = maat_machines::to_tla(&invalid, &Properties::default()).unwrap_err();
    assert!(error.contains("nowhere"), "{error}");
}
