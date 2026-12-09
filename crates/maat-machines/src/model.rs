use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Atomic,
    Compound,
    Parallel,
    Final,
    History,
}

#[derive(Debug, Clone)]
pub struct RawTransition {
    pub event: String,
    pub targets: Vec<String>,
    pub guard: Option<String>,
    pub reenter: bool,
}

#[derive(Debug, Clone)]
pub struct Node {
    pub key: String,
    pub path: Vec<String>,
    pub id: String,
    pub kind: Kind,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub initial: Option<String>,
    pub transitions: Vec<RawTransition>,
    pub on_done: Vec<RawTransition>,
    pub history_deep: bool,
    pub history_target: Vec<String>,
}

impl Node {
    pub fn display(&self) -> String {
        if self.path.is_empty() {
            "(root)".to_owned()
        } else {
            self.path.join(".")
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProblemKind {
    Invalid,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub kind: ProblemKind,
    pub state: String,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct Machine {
    pub id: String,
    pub nodes: Vec<Node>,
}

pub const ROOT: usize = 0;

fn guard_name(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Object(o) => o
            .get("type")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| Some("guard".into())),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::Array(_) => None,
    }
}

struct Parser {
    nodes: Vec<Node>,
    problems: Vec<Problem>,
    machine_id: String,
}

impl Parser {
    fn problem(&mut self, kind: ProblemKind, state: &[String], message: String) {
        let state = if state.is_empty() {
            "(root)".to_owned()
        } else {
            state.join(".")
        };
        self.problems.push(Problem {
            kind,
            state,
            message,
        });
    }

    fn transitions(&mut self, path: &[String], event: &str, value: &Value) -> Vec<RawTransition> {
        let items: Vec<&Value> = match value {
            Value::Array(items) => items.iter().collect(),
            Value::Null
            | Value::Bool(_)
            | Value::Number(_)
            | Value::String(_)
            | Value::Object(_) => vec![value],
        };
        let mut out = Vec::new();
        for item in items {
            let (target, guard, reenter) = match item {
                Value::String(s) => (Some(Value::String(s.clone())), None, false),
                Value::Object(o) => (
                    o.get("target").cloned(),
                    o.get("guard").and_then(guard_name),
                    o.get("reenter").and_then(Value::as_bool).unwrap_or(false),
                ),
                Value::Null => (None, None, false),
                Value::Bool(_) | Value::Number(_) | Value::Array(_) => {
                    self.problem(
                        ProblemKind::Invalid,
                        path,
                        format!("transition for `{event}` must be a string or an object"),
                    );
                    continue;
                }
            };
            let targets = match target {
                None | Some(Value::Null) => Vec::new(),
                Some(Value::String(s)) => vec![s],
                Some(Value::Array(list)) => list
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect(),
                Some(Value::Bool(_) | Value::Number(_) | Value::Object(_)) => {
                    self.problem(
                        ProblemKind::Invalid,
                        path,
                        format!("target for `{event}` must be a string or a list of strings"),
                    );
                    continue;
                }
            };
            out.push(RawTransition {
                event: event.to_owned(),
                targets,
                guard,
                reenter,
            });
        }
        out
    }

    fn kind(&mut self, config: &Map<String, Value>, path: &[String], has_children: bool) -> Kind {
        match config.get("type").and_then(Value::as_str) {
            Some("parallel") => Kind::Parallel,
            Some("final") => Kind::Final,
            Some("history") => Kind::History,
            Some("compound") => Kind::Compound,
            Some("atomic") => Kind::Atomic,
            Some(other) => {
                self.problem(
                    ProblemKind::Invalid,
                    path,
                    format!("unknown state type `{other}`"),
                );
                Kind::Atomic
            }
            None if has_children => Kind::Compound,
            None => Kind::Atomic,
        }
    }

    fn node_transitions(
        &mut self,
        config: &Map<String, Value>,
        path: &[String],
    ) -> Vec<RawTransition> {
        let mut transitions = Vec::new();
        if let Some(on) = config.get("on").and_then(Value::as_object) {
            for (event, value) in on {
                transitions.extend(self.transitions(path, event, value));
            }
        }
        if let Some(value) = config.get("always") {
            transitions.extend(self.transitions(path, "always", value));
        }
        if let Some(after) = config.get("after").and_then(Value::as_object) {
            for (delay, value) in after {
                transitions.extend(self.transitions(path, &format!("after:{delay}"), value));
            }
        }
        let invokes: Vec<&Value> = match config.get("invoke") {
            Some(Value::Array(items)) => items.iter().collect(),
            Some(single @ Value::Object(_)) => vec![single],
            Some(Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_)) | None => {
                Vec::new()
            }
        };
        for invoke in invokes {
            let source = invoke
                .get("id")
                .or_else(|| invoke.get("src"))
                .and_then(Value::as_str)
                .unwrap_or("actor");
            if let Some(done) = invoke.get("onDone") {
                transitions.extend(self.transitions(path, &format!("invoke.done:{source}"), done));
            }
            if let Some(error) = invoke.get("onError") {
                transitions.extend(self.transitions(
                    path,
                    &format!("invoke.error:{source}"),
                    error,
                ));
            }
        }
        transitions
    }

    fn node(
        &mut self,
        key: &str,
        path: &[String],
        parent: Option<usize>,
        config: &Map<String, Value>,
    ) -> usize {
        let index = self.nodes.len();
        let id = config.get("id").and_then(Value::as_str).map_or_else(
            || {
                if path.is_empty() {
                    self.machine_id.clone()
                } else {
                    format!("{}.{}", self.machine_id, path.join("."))
                }
            },
            str::to_owned,
        );
        let states = config.get("states").and_then(Value::as_object);
        let kind = self.kind(config, path, states.is_some_and(|s| !s.is_empty()));
        let initial = match config.get("initial") {
            Some(Value::String(s)) => Some(s.clone()),
            Some(Value::Object(o)) => o.get("target").and_then(Value::as_str).map(str::to_owned),
            Some(Value::Null | Value::Bool(_) | Value::Number(_) | Value::Array(_)) | None => None,
        };
        self.nodes.push(Node {
            key: key.to_owned(),
            path: path.to_vec(),
            id,
            kind,
            parent,
            children: Vec::new(),
            initial,
            transitions: Vec::new(),
            on_done: Vec::new(),
            history_deep: config.get("history").and_then(Value::as_str) == Some("deep"),
            history_target: match config.get("target") {
                Some(Value::String(t)) => vec![t.clone()],
                Some(Value::Array(items)) => items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect(),
                Some(Value::Null | Value::Bool(_) | Value::Number(_) | Value::Object(_)) | None => {
                    Vec::new()
                }
            },
        });

        let transitions = self.node_transitions(config, path);
        let on_done = config
            .get("onDone")
            .map_or_else(Vec::new, |v| self.transitions(path, "done", v));

        let mut children = Vec::new();
        if let Some(states) = states {
            for (child_key, child) in states {
                let Some(child_config) = child.as_object() else {
                    self.problem(
                        ProblemKind::Invalid,
                        path,
                        format!("state `{child_key}` must be an object"),
                    );
                    continue;
                };
                let mut child_path = path.to_vec();
                child_path.push(child_key.clone());
                children.push(self.node(child_key, &child_path, Some(index), child_config));
            }
        }
        if let Some(node) = self.nodes.get_mut(index) {
            node.transitions = transitions;
            node.on_done = on_done;
            node.children = children;
        }
        index
    }
}

pub fn parse(config: &Value) -> Result<(Machine, Vec<Problem>), String> {
    let Some(root) = config.as_object() else {
        return Err("a state machine must be a JSON object".into());
    };
    let machine_id = root
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("(machine)")
        .to_owned();
    let mut parser = Parser {
        nodes: Vec::new(),
        problems: Vec::new(),
        machine_id: machine_id.clone(),
    };
    parser.node("", &[], None, root);
    Ok((
        Machine {
            id: machine_id,
            nodes: parser.nodes,
        },
        parser.problems,
    ))
}
