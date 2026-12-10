#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use maat_machines::{Edge, Properties, active_part, analyze};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Machine {
    initial: usize,
    names: Vec<String>,
    events: Vec<String>,
    traces: Vec<Vec<[usize; 2]>>,
}

#[derive(Deserialize)]
struct Corpus {
    machines: BTreeMap<String, Machine>,
}

type Candidate<'e> = (String, Vec<&'e Edge>);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn observable(edge: &Edge) -> (String, String, String) {
    (
        active_part(&edge.from).to_owned(),
        edge.event.clone(),
        active_part(&edge.to).to_owned(),
    )
}

fn automatic(edge: &Edge) -> bool {
    edge.event == "always" || edge.event == "done"
}

fn advance<'e>(edges: &'e [Edge], node: &str, event: &str, to: &str) -> Vec<Candidate<'e>> {
    let mut out = Vec::new();
    let triggered: Vec<&Edge> = edges
        .iter()
        .filter(|e| e.from == node && e.event == event)
        .collect();
    if active_part(node) == to && triggered.iter().all(|e| e.guard.is_some()) {
        out.push((node.to_owned(), Vec::new()));
    }
    for first in triggered {
        let mut frontier = vec![(first.to.clone(), vec![first])];
        let mut seen = BTreeSet::from([first.to.clone()]);
        while let Some((state, path)) = frontier.pop() {
            if active_part(&state) == to {
                out.push((state.clone(), path.clone()));
            }
            for e in edges.iter().filter(|e| e.from == state && automatic(e)) {
                if seen.insert(e.to.clone()) {
                    let mut next = path.clone();
                    next.push(e);
                    frontier.push((e.to.clone(), next));
                }
            }
        }
    }
    out
}

#[test]
fn maat_matches_real_xstate_step_for_step_and_has_no_transition_xstate_never_takes() {
    let corpus: Corpus = serde_json::from_slice(
        &std::fs::read(root().join("crates/maat-machines/tests/fixtures/xstate-golden.json"))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(corpus.machines.len(), 5);
    for (name, machine) in &corpus.machines {
        let config: Value = serde_json::from_slice(
            &std::fs::read(root().join("packages/maat-playwright/e2e").join(name)).unwrap(),
        )
        .unwrap();
        let report = analyze(&config, &Properties::default());
        let initial = report.initial.clone().unwrap();
        assert_eq!(
            active_part(&initial),
            machine.names[machine.initial],
            "{name}"
        );
        let mut used: BTreeSet<(String, String, String)> = BTreeSet::new();
        for (n, trace) in machine.traces.iter().enumerate() {
            let mut current: Vec<Candidate> = vec![(initial.clone(), Vec::new())];
            for (i, [event, to]) in trace.iter().enumerate() {
                let (event, to) = (&machine.events[*event], &machine.names[*to]);
                let next: Vec<Candidate> = current
                    .iter()
                    .flat_map(|(c, _)| advance(&report.edges, c, event, to))
                    .collect();
                assert!(
                    !next.is_empty(),
                    "{name} trace {n} step {i}: XState handled {event} from {:?} and ended in `{to}`; MAAT's model cannot do that",
                    current.iter().map(|(c, _)| c).collect::<Vec<_>>()
                );
                if next.iter().all(|(state, _)| *state == next[0].0) {
                    let keys = |path: &[&'_ Edge]| -> BTreeSet<(String, String, String)> {
                        path.iter().map(|e| observable(e)).collect()
                    };
                    let shared = next
                        .iter()
                        .map(|(_, path)| keys(path))
                        .reduce(|a, b| a.intersection(&b).cloned().collect())
                        .unwrap_or_default();
                    used.extend(shared);
                }
                current = next;
            }
        }
        let unexercised: Vec<String> = report
            .edges
            .iter()
            .filter(|e| !used.contains(&observable(e)))
            .map(|e| format!("{} --{}--> {}", e.from, e.event, e.to))
            .collect();
        assert!(
            unexercised.is_empty(),
            "{name}: MAAT's model has transitions real XState never took: {unexercised:#?}"
        );
    }
}
