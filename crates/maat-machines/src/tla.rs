use std::collections::BTreeSet;
use std::fmt::Write as _;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::analysis::{FindingKind, Properties, analyze, matches};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TlaExport {
    pub module: String,
    pub spec: String,
    pub config: String,
    pub states: usize,
    pub transitions: usize,
}

fn module_name(machine: &str) -> String {
    let body: String = machine
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!("Maat_{body}")
}

fn string(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn set<'a>(items: impl IntoIterator<Item = &'a String>) -> String {
    let items: Vec<String> = items.into_iter().map(|s| string(s)).collect();
    format!("{{{}}}", items.join(", "))
}

pub fn to_tla(config: &Value, props: &Properties) -> Result<TlaExport, String> {
    let report = analyze(config, props);
    let blocking: Vec<String> = report
        .findings
        .iter()
        .filter(|f| matches!(f.kind, FindingKind::Invalid | FindingKind::Unsupported))
        .map(|f| f.message.clone())
        .collect();
    let initial = match report.initial.clone() {
        Some(initial) if blocking.is_empty() => initial,
        Some(_) | None => {
            return Err(format!(
                "the machine cannot be exported: {}",
                blocking.join("; ")
            ));
        }
    };
    let module = module_name(&report.machine);
    let reached: BTreeSet<&String> = std::iter::once(&initial)
        .chain(report.edges.iter().flat_map(|e| [&e.from, &e.to]))
        .collect();
    let finals: Vec<&String> = report
        .finals
        .iter()
        .filter(|f| reached.contains(f))
        .collect();
    let forbidden: Vec<&String> = reached
        .iter()
        .copied()
        .filter(|s| props.forbidden.iter().any(|p| matches(s, p)))
        .collect();
    let mut transitions: BTreeSet<(&str, &str, &str)> = BTreeSet::new();
    for e in &report.edges {
        transitions.insert((e.from.as_str(), e.event.as_str(), e.to.as_str()));
    }

    let mut spec = String::new();
    let _ = writeln!(spec, "---- MODULE {module} ----");
    let _ = writeln!(spec, "VARIABLES state\n");
    let _ = writeln!(spec, "States == {}\n", set(reached.iter().copied()));
    let _ = writeln!(spec, "Finals == {}\n", set(finals.iter().copied()));
    let _ = writeln!(spec, "Init == state = {}\n", string(&initial));
    let _ = writeln!(spec, "Step(from, on, to) == state = from /\\ state' = to\n");
    let _ = writeln!(spec, "Done == state \\in Finals /\\ UNCHANGED state\n");
    let _ = writeln!(spec, "Next ==");
    for (from, on, to) in &transitions {
        let _ = writeln!(
            spec,
            "    \\/ Step({}, {}, {})",
            string(from),
            string(on),
            string(to)
        );
    }
    let _ = writeln!(spec, "    \\/ Done\n");
    let _ = writeln!(spec, "Spec == Init /\\ [][Next]_state\n");
    let _ = writeln!(spec, "TypeOK == state \\in States\n");
    let _ = writeln!(
        spec,
        "Allowed == state \\notin {}\n",
        set(forbidden.iter().copied())
    );
    let _ = writeln!(spec, "====");

    let config = "SPECIFICATION Spec\nINVARIANTS TypeOK Allowed\nCHECK_DEADLOCK TRUE\n".to_owned();
    Ok(TlaExport {
        module,
        spec,
        config,
        states: reached.len(),
        transitions: transitions.len(),
    })
}
