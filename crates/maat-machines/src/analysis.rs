use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::graph::{Edge, Graph, build};
use crate::model::{ProblemKind, parse};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PassThrough {
    pub to: String,
    pub via: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Properties {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub forbidden: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub must_reach: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub must_pass_through: Vec<PassThrough>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FindingKind {
    Invalid,
    Unsupported,
    Unreachable,
    DeadEnd,
    Forbidden,
    NotReachable,
    Bypass,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Finding {
    pub kind: FindingKind,
    pub state: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub counterexample: Vec<Edge>,
}

impl Finding {
    pub const fn blocks(&self) -> bool {
        !matches!(self.kind, FindingKind::Unsupported)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TestPath {
    pub covers: Edge,
    pub steps: Vec<Edge>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Report {
    pub machine: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial: Option<String>,
    pub states: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub finals: Vec<String>,
    pub edges: Vec<Edge>,
    pub findings: Vec<Finding>,
}

impl Report {
    pub fn is_clean(&self) -> bool {
        self.findings.is_empty()
    }

    pub fn has_blocking(&self) -> bool {
        self.findings.iter().any(Finding::blocks)
    }
}

fn leaf_matches(leaf: &str, part: &str) -> bool {
    leaf == part
        || leaf
            .strip_prefix(part)
            .is_some_and(|rest| rest.starts_with('.'))
}

pub fn matches(configuration: &str, pattern: &str) -> bool {
    let active = crate::graph::active_part(configuration);
    pattern.split('&').map(str::trim).all(|part| {
        active
            .split(crate::graph::SEPARATOR)
            .any(|leaf| leaf_matches(leaf, part))
    })
}

pub fn describe(path: &[Edge]) -> String {
    if path.is_empty() {
        return "the initial state".into();
    }
    path.iter()
        .map(|e| match &e.guard {
            Some(g) => format!("{} [{g}] → {}", e.event, e.to),
            None => format!("{} → {}", e.event, e.to),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn check_patterns(graph: &Graph, props: &Properties, findings: &mut Vec<Finding>) -> bool {
    let named = props
        .forbidden
        .iter()
        .chain(&props.must_reach)
        .chain(props.must_pass_through.iter().flat_map(|p| [&p.to, &p.via]));
    let mut ok = true;
    for pattern in named {
        let known = pattern
            .split('&')
            .map(str::trim)
            .all(|part| graph.leaves.iter().any(|leaf| leaf_matches(leaf, part)));
        if !known {
            ok = false;
            findings.push(Finding {
                kind: FindingKind::Invalid,
                state: pattern.clone(),
                message: format!(
                    "property refers to `{pattern}`, which is not a state of the machine"
                ),
                counterexample: Vec::new(),
            });
        }
    }
    ok
}

fn check_graph(graph: &Graph, props: &Properties, findings: &mut Vec<Finding>) {
    let reach = graph.shortest_paths(&BTreeSet::new());
    for (state, is_final) in &graph.states {
        if !reach.contains_key(state) {
            findings.push(Finding {
                kind: FindingKind::Unreachable,
                state: state.clone(),
                message: format!("state `{state}` cannot be reached from `{}`", graph.initial),
                counterexample: Vec::new(),
            });
        } else if !is_final && graph.outgoing(state).next().is_none() {
            let path = reach.get(state).cloned().unwrap_or_default();
            findings.push(Finding {
                kind: FindingKind::DeadEnd,
                state: state.clone(),
                message: format!(
                    "state `{state}` is not final but no transition leaves it (reached by: {})",
                    describe(&path)
                ),
                counterexample: path,
            });
        }
    }
    for pattern in &props.forbidden {
        let hit = reach
            .iter()
            .filter(|(s, _)| matches(s, pattern))
            .min_by_key(|(_, p)| p.len());
        if let Some((state, path)) = hit {
            findings.push(Finding {
                kind: FindingKind::Forbidden,
                state: state.clone(),
                message: format!("forbidden state `{state}` is reachable: {}", describe(path)),
                counterexample: path.clone(),
            });
        }
    }
    for pattern in &props.must_reach {
        if !reach.keys().any(|s| matches(s, pattern)) {
            findings.push(Finding {
                kind: FindingKind::NotReachable,
                state: pattern.clone(),
                message: format!(
                    "`{pattern}` must be reachable but no path from `{}` leads to it",
                    graph.initial
                ),
                counterexample: Vec::new(),
            });
        }
    }
    for rule in &props.must_pass_through {
        let avoid: BTreeSet<String> = graph
            .states
            .keys()
            .filter(|s| matches(s, &rule.via))
            .cloned()
            .collect();
        let bypass = graph.shortest_paths(&avoid);
        let hit = bypass
            .iter()
            .filter(|(s, _)| matches(s, &rule.to))
            .min_by_key(|(_, p)| p.len());
        if let Some((state, path)) = hit {
            findings.push(Finding {
                kind: FindingKind::Bypass,
                state: state.clone(),
                message: format!(
                    "`{state}` is reachable without passing through `{}`: {}",
                    rule.via,
                    describe(path)
                ),
                counterexample: path.clone(),
            });
        }
    }
}

pub fn analyze(config: &Value, props: &Properties) -> Report {
    let (machine, problems) = match parse(config) {
        Ok(parsed) => parsed,
        Err(message) => {
            return Report {
                machine: String::new(),
                initial: None,
                states: Vec::new(),
                finals: Vec::new(),
                edges: Vec::new(),
                findings: vec![Finding {
                    kind: FindingKind::Invalid,
                    state: "(root)".into(),
                    message,
                    counterexample: Vec::new(),
                }],
            };
        }
    };
    let (graph, graph_problems) = build(&machine);
    let mut findings: Vec<Finding> = problems
        .into_iter()
        .chain(graph_problems)
        .map(|p| Finding {
            kind: match p.kind {
                ProblemKind::Invalid => FindingKind::Invalid,
                ProblemKind::Unsupported => FindingKind::Unsupported,
            },
            state: p.state,
            message: p.message,
            counterexample: Vec::new(),
        })
        .collect();
    let Some(graph) = graph else {
        return Report {
            machine: machine.id,
            initial: None,
            states: Vec::new(),
            finals: Vec::new(),
            edges: Vec::new(),
            findings,
        };
    };
    if findings.is_empty() && check_patterns(&graph, props, &mut findings) {
        check_graph(&graph, props, &mut findings);
    }
    Report {
        machine: machine.id,
        initial: Some(graph.initial.clone()),
        states: graph.states.keys().cloned().collect(),
        finals: graph
            .states
            .iter()
            .filter(|(_, f)| **f)
            .map(|(s, _)| s.clone())
            .collect(),
        edges: graph.edges,
        findings,
    }
}

pub fn test_paths(config: &Value) -> Result<Vec<TestPath>, String> {
    let (machine, problems) = parse(config)?;
    let (graph, graph_problems) = build(&machine);
    if let Some(p) = problems.iter().chain(&graph_problems).next() {
        return Err(format!("{}: {}", p.state, p.message));
    }
    let graph = graph.ok_or("the machine has no initial state")?;
    let reach = graph.shortest_paths(&BTreeSet::new());
    let mut paths: Vec<TestPath> = graph
        .edges
        .iter()
        .filter_map(|edge| {
            let mut steps = reach.get(&edge.from)?.clone();
            steps.push(edge.clone());
            Some(TestPath {
                covers: edge.clone(),
                steps,
            })
        })
        .collect();
    paths.sort_by(|a, b| (a.steps.len(), &a.covers).cmp(&(b.steps.len(), &b.covers)));
    Ok(paths)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Overview {
    pub report: Report,
    pub test_paths: Vec<TestPath>,
}

pub fn overview(config: &Value) -> Overview {
    Overview {
        report: analyze(config, &Properties::default()),
        test_paths: test_paths(config).unwrap_or_default(),
    }
}
