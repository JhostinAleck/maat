use std::collections::{BTreeMap, BTreeSet, VecDeque};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::{Kind, Machine, Problem, ProblemKind, ROOT, RawTransition};

pub const MAX_CONFIGURATIONS: usize = 10_000;
const MAX_CHOICES: usize = 512;
pub const SEPARATOR: &str = " | ";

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
    pub leaves: Vec<String>,
    pub edges: Vec<Edge>,
}

#[derive(Debug, Clone)]
struct Resolved {
    source: usize,
    targets: Vec<usize>,
    reenter: bool,
    guard: Option<String>,
    event: String,
}

type Leaves = BTreeSet<usize>;
type Successor = (String, Option<String>, Leaves);

struct Semantics<'m> {
    m: &'m Machine,
    problems: Vec<Problem>,
    transitions: Vec<Resolved>,
    by_node: BTreeMap<usize, Vec<usize>>,
    done_by_node: BTreeMap<usize, Vec<usize>>,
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

impl<'m> Semantics<'m> {
    fn new(m: &'m Machine) -> Self {
        let mut s = Self {
            m,
            problems: Vec::new(),
            transitions: Vec::new(),
            by_node: BTreeMap::new(),
            done_by_node: BTreeMap::new(),
        };
        for (index, node) in m.nodes.iter().enumerate() {
            for t in &node.transitions {
                if let Some(id) = s.resolve_transition(index, t) {
                    s.by_node.entry(index).or_default().push(id);
                }
            }
            for t in &node.on_done {
                if let Some(id) = s.resolve_transition(index, t) {
                    s.done_by_node.entry(index).or_default().push(id);
                }
            }
        }
        s
    }

    fn name(&self, node: usize) -> String {
        self.m
            .nodes
            .get(node)
            .map_or_else(String::new, crate::model::Node::display)
    }

    fn problem(&mut self, kind: ProblemKind, node: usize, message: String) {
        let problem = Problem {
            kind,
            state: self.name(node),
            message,
        };
        if !self.problems.contains(&problem) {
            self.problems.push(problem);
        }
    }

    fn resolve_transition(&mut self, source: usize, t: &RawTransition) -> Option<usize> {
        let mut targets = Vec::new();
        for target in &t.targets {
            match resolve(self.m, source, target) {
                Ok(n) => targets.push(n),
                Err(message) => {
                    self.problem(ProblemKind::Invalid, source, message);
                    return None;
                }
            }
        }
        self.transitions.push(Resolved {
            source,
            targets,
            reenter: t.reenter,
            guard: t.guard.clone(),
            event: t.event.clone(),
        });
        Some(self.transitions.len() - 1)
    }

    fn kind(&self, n: usize) -> Option<Kind> {
        self.m.nodes.get(n).map(|node| node.kind)
    }

    fn parent(&self, n: usize) -> Option<usize> {
        self.m.nodes.get(n).and_then(|node| node.parent)
    }

    fn children(&self, n: usize) -> Vec<usize> {
        self.m
            .nodes
            .get(n)
            .map_or_else(Vec::new, |node| node.children.clone())
    }

    fn is_descendant(&self, a: usize, b: usize) -> bool {
        let mut current = self.parent(a);
        while let Some(p) = current {
            if p == b {
                return true;
            }
            current = self.parent(p);
        }
        false
    }

    fn proper_ancestors(&self, n: usize, to: Option<usize>) -> Vec<usize> {
        let mut out = Vec::new();
        if Some(n) == to {
            return out;
        }
        let mut current = self.parent(n);
        while let Some(p) = current {
            if Some(p) == to {
                break;
            }
            out.push(p);
            current = self.parent(p);
        }
        out
    }

    fn domain(&self, t: &Resolved) -> usize {
        if !t.reenter
            && t.targets
                .iter()
                .all(|&s| s == t.source || self.is_descendant(s, t.source))
        {
            return t.source;
        }
        let mut nodes = t.targets.clone();
        nodes.push(t.source);
        let Some((&head, tail)) = nodes.split_first() else {
            return ROOT;
        };
        self.proper_ancestors(head, None)
            .into_iter()
            .find(|&a| tail.iter().all(|&s| self.is_descendant(s, a)))
            .unwrap_or(ROOT)
    }

    fn active(&self, leaves: &Leaves) -> BTreeSet<usize> {
        let mut out = BTreeSet::new();
        for &leaf in leaves {
            out.insert(leaf);
            out.extend(self.proper_ancestors(leaf, None));
        }
        out
    }

    fn is_in_final(&self, active: &BTreeSet<usize>, n: usize) -> bool {
        match self.kind(n) {
            Some(Kind::Compound) => self
                .children(n)
                .iter()
                .any(|c| self.kind(*c) == Some(Kind::Final) && active.contains(c)),
            Some(Kind::Parallel) => self
                .children(n)
                .iter()
                .all(|c| self.is_in_final(active, *c)),
            Some(Kind::Final) => true,
            Some(Kind::Atomic | Kind::History) | None => false,
        }
    }

    fn exit_set(&self, t: &Resolved, active: &BTreeSet<usize>) -> BTreeSet<usize> {
        let mut out = BTreeSet::new();
        if t.targets.is_empty() {
            return out;
        }
        let domain = self.domain(t);
        if t.reenter && t.source == domain {
            out.insert(domain);
        }
        out.extend(
            active
                .iter()
                .copied()
                .filter(|&s| self.is_descendant(s, domain)),
        );
        out
    }

    fn default_entry(&mut self, n: usize, out: &mut BTreeSet<usize>) -> bool {
        out.insert(n);
        match self.kind(n) {
            Some(Kind::Atomic | Kind::Final) => true,
            Some(Kind::Compound) => {
                let initial = self.m.nodes.get(n).and_then(|node| node.initial.clone());
                let Some(initial) = initial else {
                    self.problem(
                        ProblemKind::Invalid,
                        n,
                        "compound state has no `initial`".into(),
                    );
                    return false;
                };
                if let Some(child) = walk(self.m, n, &initial) {
                    self.default_entry(child, out)
                } else {
                    self.problem(
                        ProblemKind::Invalid,
                        n,
                        format!("`initial` names `{initial}`, which is not a child state"),
                    );
                    false
                }
            }
            Some(Kind::Parallel) => {
                let mut ok = true;
                for child in self.children(n) {
                    ok &= self.default_entry(child, out);
                }
                ok
            }
            Some(Kind::History) | None => {
                self.problem(
                    ProblemKind::Unsupported,
                    n,
                    "history states are not analyzed yet".into(),
                );
                false
            }
        }
    }

    fn entry_set(&mut self, t: &Resolved) -> Option<BTreeSet<usize>> {
        let domain = self.domain(t);
        let mut enter = BTreeSet::new();
        for &s in &t.targets {
            if !self.default_entry(s, &mut enter) {
                return None;
            }
        }
        for &s in &t.targets {
            let mut ancestors = self.proper_ancestors(s, Some(domain));
            if self.kind(domain) == Some(Kind::Parallel) {
                ancestors.push(domain);
            }
            for anc in ancestors {
                enter.insert(anc);
                if self.kind(anc) == Some(Kind::Parallel) {
                    for region in self.children(anc) {
                        let covered = enter
                            .iter()
                            .any(|e| *e == region || self.is_descendant(*e, region));
                        if !covered && !self.default_entry(region, &mut enter) {
                            return None;
                        }
                    }
                }
            }
        }
        Some(enter)
    }

    fn apply(&mut self, leaves: &Leaves, chosen: &[usize]) -> Option<Leaves> {
        let active = self.active(leaves);
        let mut exit = BTreeSet::new();
        let mut enter = BTreeSet::new();
        for &id in chosen {
            let t = self.transitions.get(id)?.clone();
            if t.targets.is_empty() {
                continue;
            }
            exit.extend(self.exit_set(&t, &active));
            enter.extend(self.entry_set(&t)?);
        }
        let next: BTreeSet<usize> = active.difference(&exit).copied().chain(enter).collect();
        Some(
            next.into_iter()
                .filter(|n| matches!(self.kind(*n), Some(Kind::Atomic | Kind::Final)))
                .collect(),
        )
    }

    fn choices(&self, leaf: usize, event: &str) -> Vec<Option<usize>> {
        let mut out = Vec::new();
        let mut chain = vec![leaf];
        chain.extend(self.proper_ancestors(leaf, None));
        for node in chain {
            for &id in self.by_node.get(&node).map_or(&[][..], Vec::as_slice) {
                let Some(t) = self.transitions.get(id) else {
                    continue;
                };
                if t.event != event {
                    continue;
                }
                out.push(Some(id));
                if t.guard.is_none() {
                    return out;
                }
            }
        }
        out.push(None);
        out
    }

    fn conflict_free(&self, candidate: &[usize], active: &BTreeSet<usize>) -> Vec<Vec<usize>> {
        let mut sets: Vec<Vec<usize>> = vec![Vec::new()];
        for &t1 in candidate {
            let Some(r1) = self.transitions.get(t1) else {
                continue;
            };
            let exit1 = self.exit_set(r1, active);
            let mut next = Vec::new();
            for set in sets {
                let conflicts: Vec<usize> = set
                    .iter()
                    .copied()
                    .filter(|&t2| {
                        self.transitions
                            .get(t2)
                            .is_some_and(|r2| !exit1.is_disjoint(&self.exit_set(r2, active)))
                    })
                    .collect();
                if conflicts.is_empty() {
                    let mut with = set.clone();
                    with.push(t1);
                    next.push(with);
                    continue;
                }
                let descends = conflicts.iter().all(|&t2| {
                    self.transitions
                        .get(t2)
                        .is_some_and(|r2| self.is_descendant(r1.source, r2.source))
                });
                let mut replaced: Vec<usize> = set
                    .iter()
                    .copied()
                    .filter(|t| !conflicts.contains(t))
                    .collect();
                replaced.push(t1);
                if !descends {
                    next.push(set);
                }
                next.push(replaced);
            }
            next.sort();
            next.dedup();
            sets = next;
        }
        sets
    }

    fn events(&self, active: &BTreeSet<usize>) -> Vec<String> {
        let mut events: Vec<String> = active
            .iter()
            .flat_map(|n| self.by_node.get(n).cloned().unwrap_or_default())
            .filter_map(|id| self.transitions.get(id).map(|t| t.event.clone()))
            .collect();
        events.sort();
        events.dedup();
        events
    }

    fn successors(&mut self, leaves: &Leaves) -> Option<Vec<Successor>> {
        let active = self.active(leaves);
        let mut out = Vec::new();
        for event in self.events(&active) {
            let per_leaf: Vec<Vec<Option<usize>>> =
                leaves.iter().map(|&l| self.choices(l, &event)).collect();
            let combinations: usize = per_leaf.iter().map(Vec::len).product();
            if combinations > MAX_CHOICES {
                return None;
            }
            let mut combos: Vec<Vec<usize>> = vec![Vec::new()];
            for options in &per_leaf {
                combos = combos
                    .into_iter()
                    .flat_map(|c| {
                        options.iter().map(move |o| {
                            let mut next = c.clone();
                            if let Some(id) = o
                                && !next.contains(id)
                            {
                                next.push(*id);
                            }
                            next
                        })
                    })
                    .collect();
            }
            combos.sort();
            combos.dedup();
            for combo in combos {
                for set in self.conflict_free(&combo, &active) {
                    if !set.is_empty() {
                        self.push_successor(leaves, &set, &event, &mut out);
                    }
                }
            }
        }
        let done_sources: Vec<usize> = self
            .done_by_node
            .keys()
            .copied()
            .filter(|n| active.contains(n) && self.is_in_final(&active, *n))
            .collect();
        for source in done_sources {
            let ids = self.done_by_node.get(&source).cloned().unwrap_or_default();
            for id in ids {
                self.push_successor(leaves, &[id], "done", &mut out);
                if self.transitions.get(id).is_some_and(|t| t.guard.is_none()) {
                    break;
                }
            }
        }
        Some(out)
    }

    fn push_successor(
        &mut self,
        leaves: &Leaves,
        set: &[usize],
        event: &str,
        out: &mut Vec<Successor>,
    ) {
        if set.iter().all(|id| {
            self.transitions
                .get(*id)
                .is_some_and(|t| t.targets.is_empty())
        }) {
            return;
        }
        let mut guards: Vec<String> = set
            .iter()
            .filter_map(|id| self.transitions.get(*id)?.guard.clone())
            .collect();
        guards.sort();
        guards.dedup();
        let guard = (!guards.is_empty()).then(|| guards.join(" && "));
        if let Some(next) = self.apply(leaves, set) {
            out.push((event.to_owned(), guard, next));
        }
    }

    fn config_name(&self, leaves: &Leaves) -> String {
        let mut names: Vec<String> = leaves.iter().map(|l| self.name(*l)).collect();
        names.sort();
        names.join(SEPARATOR)
    }

    fn atomic(&self, nodes: BTreeSet<usize>) -> Leaves {
        nodes
            .into_iter()
            .filter(|n| matches!(self.kind(*n), Some(Kind::Atomic | Kind::Final)))
            .collect()
    }
}

pub fn build(machine: &Machine) -> (Option<Graph>, Vec<Problem>) {
    let mut sem = Semantics::new(machine);
    let mut initial_nodes = BTreeSet::new();
    if !sem.default_entry(ROOT, &mut initial_nodes) {
        return (None, sem.problems);
    }
    let initial = sem.atomic(initial_nodes);
    let initial_name = sem.config_name(&initial);
    let mut seen: BTreeMap<String, Leaves> =
        BTreeMap::from([(initial_name.clone(), initial.clone())]);
    let mut edges = BTreeSet::new();
    let mut queue = VecDeque::from([initial]);
    let mut truncated = false;
    while let Some(leaves) = queue.pop_front() {
        let from = sem.config_name(&leaves);
        let Some(successors) = sem.successors(&leaves) else {
            let message = format!(
                "more than {MAX_CHOICES} simultaneous transition choices from `{from}`; analysis incomplete"
            );
            sem.problem(ProblemKind::Unsupported, ROOT, message);
            break;
        };
        for (event, guard, next) in successors {
            let to = sem.config_name(&next);
            edges.insert(Edge {
                from: from.clone(),
                event,
                to: to.clone(),
                guard,
            });
            if seen.contains_key(&to) {
                continue;
            }
            if seen.len() >= MAX_CONFIGURATIONS {
                truncated = true;
                continue;
            }
            seen.insert(to, next.clone());
            queue.push_back(next);
        }
    }
    if truncated {
        let message = format!(
            "the state space exceeds {MAX_CONFIGURATIONS} configurations; analysis incomplete"
        );
        sem.problem(ProblemKind::Unsupported, ROOT, message);
    }

    let leaves: Vec<usize> = (0..machine.nodes.len())
        .filter(|i| *i != ROOT && matches!(sem.kind(*i), Some(Kind::Atomic | Kind::Final)))
        .collect();
    let reached: BTreeSet<usize> = seen.values().flatten().copied().collect();
    let mut states: BTreeMap<String, bool> = seen
        .iter()
        .map(|(name, l)| (name.clone(), sem.is_in_final(&sem.active(l), ROOT)))
        .collect();
    for leaf in &leaves {
        if !reached.contains(leaf) {
            states.insert(sem.name(*leaf), sem.kind(*leaf) == Some(Kind::Final));
        }
    }
    let graph = Graph {
        initial: initial_name,
        states,
        leaves: leaves.iter().map(|l| sem.name(*l)).collect(),
        edges: edges.into_iter().collect(),
    };
    let mut problems = sem.problems;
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
