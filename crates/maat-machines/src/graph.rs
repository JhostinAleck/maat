use std::collections::{BTreeMap, BTreeSet, VecDeque};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::{Kind, Machine, Problem, ProblemKind, ROOT, RawTransition};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
pub struct Edge {
    pub from: String,
    pub event: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Graph {
    pub initial: String,
    pub states: BTreeMap<String, bool>,
    pub edges: Vec<Edge>,
}

fn walk(machine: &Machine, from: usize, path: &str) -> Option<usize> {
    let mut current = from;
    for key in path.split('.').filter(|k| !k.is_empty()) {
        current = *machine
            .nodes
            .get(current)?
            .children
            .iter()
            .find(|c| machine.nodes.get(**c).is_some_and(|n| n.key == key))?;
    }
    Some(current)
}

pub fn resolve(machine: &Machine, defining: usize, target: &str) -> Result<usize, String> {
    let node = machine.nodes.get(defining).ok_or("unknown state")?;
    if let Some(rest) = target.strip_prefix('#') {
        if let Some(found) = machine.nodes.iter().position(|n| n.id == rest) {
            return Ok(found);
        }
        let (id, path) = rest.split_once('.').unwrap_or((rest, ""));
        let base = machine
            .nodes
            .iter()
            .position(|n| n.id == id)
            .ok_or_else(|| format!("no state has id `{id}`"))?;
        return walk(machine, base, path)
            .ok_or_else(|| format!("target `{target}` does not exist"));
    }
    if let Some(child) = target.strip_prefix('.') {
        return walk(machine, defining, child)
            .ok_or_else(|| format!("target `{target}` does not exist"));
    }
    let parent = node.parent.ok_or_else(|| {
        format!("target `{target}` is not valid from the root; did you mean `.{target}`?")
    })?;
    walk(machine, parent, target).ok_or_else(|| format!("target `{target}` does not exist"))
}

pub fn enter(machine: &Machine, mut node: usize, problems: &mut Vec<Problem>) -> Option<usize> {
    loop {
        let n = machine.nodes.get(node)?;
        match n.kind {
            Kind::Atomic | Kind::Final => return Some(node),
            Kind::Parallel | Kind::History => return None,
            Kind::Compound => {
                let Some(initial) = n.initial.as_deref() else {
                    problems.push(Problem {
                        kind: ProblemKind::Invalid,
                        state: n.display(),
                        message: "compound state has no `initial`".into(),
                    });
                    return None;
                };
                if let Some(child) = walk(machine, node, initial) {
                    node = child;
                } else {
                    problems.push(Problem {
                        kind: ProblemKind::Invalid,
                        state: n.display(),
                        message: format!("`initial` names `{initial}`, which is not a child state"),
                    });
                    return None;
                }
            }
        }
    }
}

fn ancestors(machine: &Machine, leaf: usize) -> Vec<usize> {
    let mut chain = vec![leaf];
    let mut current = leaf;
    while let Some(parent) = machine.nodes.get(current).and_then(|n| n.parent) {
        chain.push(parent);
        current = parent;
    }
    chain
}

struct Builder<'m> {
    machine: &'m Machine,
    problems: Vec<Problem>,
    edges: BTreeSet<Edge>,
}

impl Builder<'_> {
    fn name(&self, node: usize) -> String {
        self.machine
            .nodes
            .get(node)
            .map_or_else(String::new, crate::model::Node::display)
    }

    fn follow(&mut self, from_leaf: usize, defining: usize, t: &RawTransition) {
        let Some(target) = t.targets.first() else {
            return;
        };
        let resolved = match resolve(self.machine, defining, target) {
            Ok(n) => n,
            Err(message) => {
                self.problems.push(Problem {
                    kind: ProblemKind::Invalid,
                    state: self.name(defining),
                    message,
                });
                return;
            }
        };
        let mut sink = Vec::new();
        if let Some(leaf) = enter(self.machine, resolved, &mut sink) {
            self.edges.insert(Edge {
                from: self.name(from_leaf),
                event: t.event.clone(),
                to: self.name(leaf),
                guard: t.guard.clone(),
            });
        }
        self.problems.extend(sink);
    }

    fn leaf_edges(&mut self, leaf: usize) {
        let chain = ancestors(self.machine, leaf);
        let mut events: Vec<String> = chain
            .iter()
            .filter_map(|n| self.machine.nodes.get(*n))
            .flat_map(|n| n.transitions.iter().map(|t| t.event.clone()))
            .collect();
        events.sort();
        events.dedup();
        for event in events {
            'levels: for &level in &chain {
                let candidates: Vec<RawTransition> =
                    self.machine.nodes.get(level).map_or_else(Vec::new, |n| {
                        n.transitions
                            .iter()
                            .filter(|t| t.event == event)
                            .cloned()
                            .collect()
                    });
                for t in &candidates {
                    self.follow(leaf, level, t);
                    if t.guard.is_none() {
                        break 'levels;
                    }
                }
            }
        }
        if self
            .machine
            .nodes
            .get(leaf)
            .is_some_and(|n| n.kind == Kind::Final)
            && let Some(parent) = self.machine.nodes.get(leaf).and_then(|n| n.parent)
        {
            let done: Vec<RawTransition> = self
                .machine
                .nodes
                .get(parent)
                .map_or_else(Vec::new, |p| p.on_done.clone());
            for t in &done {
                self.follow(leaf, parent, t);
            }
        }
    }
}

pub fn build(machine: &Machine) -> (Option<Graph>, Vec<Problem>) {
    let mut builder = Builder {
        machine,
        problems: Vec::new(),
        edges: BTreeSet::new(),
    };
    let initial = enter(machine, ROOT, &mut builder.problems);
    let leaves: Vec<usize> = (0..machine.nodes.len())
        .filter(|i| {
            machine
                .nodes
                .get(*i)
                .is_some_and(|n| matches!(n.kind, Kind::Atomic | Kind::Final) && n.parent.is_some())
        })
        .collect();
    for &leaf in &leaves {
        builder.leaf_edges(leaf);
    }
    let Some(initial) = initial else {
        return (None, builder.problems);
    };
    let states = leaves
        .iter()
        .filter_map(|l| machine.nodes.get(*l))
        .map(|n| (n.display(), n.kind == Kind::Final))
        .collect();
    let graph = Graph {
        initial: builder.name(initial),
        states,
        edges: builder.edges.into_iter().collect(),
    };
    let mut problems = builder.problems;
    problems.sort_by(|a, b| (&a.state, &a.message).cmp(&(&b.state, &b.message)));
    problems.dedup();
    (Some(graph), problems)
}

impl Graph {
    pub fn outgoing(&self, state: &str) -> impl Iterator<Item = &Edge> {
        self.edges.iter().filter(move |e| e.from == state)
    }

    pub fn shortest_paths(&self, avoid: &BTreeSet<String>) -> BTreeMap<String, Vec<Edge>> {
        let mut paths: BTreeMap<String, Vec<Edge>> = BTreeMap::new();
        if avoid.contains(&self.initial) {
            return paths;
        }
        paths.insert(self.initial.clone(), Vec::new());
        let mut queue = VecDeque::from([self.initial.clone()]);
        while let Some(state) = queue.pop_front() {
            let base = paths.get(&state).cloned().unwrap_or_default();
            for edge in self.outgoing(&state) {
                if paths.contains_key(&edge.to) || avoid.contains(&edge.to) {
                    continue;
                }
                let mut path = base.clone();
                path.push(edge.clone());
                paths.insert(edge.to.clone(), path);
                queue.push_back(edge.to.clone());
            }
        }
        paths
    }
}
