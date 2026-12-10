use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::confined;
use crate::conformance::Step;

pub const TRANSITION_EVENT: &str = "maat.transition";

fn files(root: &Path, entries: &[String]) -> Result<Vec<(String, PathBuf)>, String> {
    let mut out = Vec::new();
    for entry in entries {
        let path = confined(root, entry)
            .ok_or_else(|| format!("`{entry}` must stay inside the repository"))?;
        if path.is_dir() {
            let mut found: Vec<PathBuf> = std::fs::read_dir(&path)
                .map_err(|e| format!("{entry}: {e}"))?
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "json" || x == "jsonl"))
                .collect();
            found.sort();
            out.extend(found.into_iter().map(|p| {
                let name = p
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                (format!("{}/{name}", entry.trim_end_matches('/')), p)
            }));
        } else if path.is_file() {
            out.push((entry.clone(), path));
        } else {
            return Err(format!("`{entry}` does not exist"));
        }
    }
    Ok(out)
}

fn documents(text: &str) -> Vec<Value> {
    serde_json::from_str::<Value>(text).map_or_else(
        |_| {
            text.lines()
                .filter(|l| !l.trim().is_empty())
                .filter_map(|l| serde_json::from_str(l).ok())
                .collect()
        },
        |v| vec![v],
    )
}

fn array<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

fn attribute(attributes: &Value, key: &str) -> Option<String> {
    attributes.as_array()?.iter().find_map(|a| {
        (a.get("key")?.as_str()? == key).then(|| {
            let v = a.get("value")?;
            v.get("stringValue")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .or_else(|| v.as_str().map(str::to_owned))
        })?
    })
}

fn time(value: Option<&Value>) -> u128 {
    match value {
        Some(Value::String(s)) => s.parse().unwrap_or(0),
        Some(Value::Number(n)) => n.as_u64().map_or(0, u128::from),
        Some(_) | None => 0,
    }
}

#[derive(Debug, Default)]
pub struct Observed {
    pub steps: Vec<Step>,
    pub malformed: usize,
    pub files: Vec<String>,
}

pub fn read(root: &Path, entries: &[String]) -> Result<Observed, String> {
    let mut observed = Observed::default();
    let mut timed: Vec<(String, u128, usize, Step)> = Vec::new();
    for (name, path) in files(root, entries)? {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{name}: {e}"))?;
        observed.files.push(name);
        for document in documents(&text) {
            for resource in array(&document, "resourceSpans") {
                let scopes = array(resource, "scopeSpans")
                    .chain(array(resource, "instrumentationLibrarySpans"));
                for scope in scopes {
                    for span in array(scope, "spans") {
                        let trace = span
                            .get("traceId")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned();
                        for event in array(span, "events").filter(|e| {
                            e.get("name").and_then(Value::as_str) == Some(TRANSITION_EVENT)
                        }) {
                            let attrs = event.get("attributes").unwrap_or(&Value::Null);
                            let field = |k: &str| attribute(attrs, k);
                            let (Some(machine), Some(from), Some(on), Some(to)) = (
                                field("maat.machine"),
                                field("maat.from"),
                                field("maat.event"),
                                field("maat.to"),
                            ) else {
                                observed.malformed += 1;
                                continue;
                            };
                            let session = field("maat.session").unwrap_or_else(|| trace.clone());
                            let order = timed.len();
                            timed.push((
                                session.clone(),
                                time(event.get("timeUnixNano")),
                                order,
                                Step {
                                    machine,
                                    from,
                                    event: on,
                                    to,
                                    session: Some(session.clone()),
                                    run: format!("otlp#{session}"),
                                },
                            ));
                        }
                    }
                }
            }
        }
    }
    timed.sort_by(|a, b| (&a.0, a.1, a.2).cmp(&(&b.0, b.1, b.2)));
    observed
        .steps
        .extend(timed.into_iter().map(|(_, _, _, step)| step));
    Ok(observed)
}
