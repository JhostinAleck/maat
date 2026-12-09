use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

use globset::Glob;
use maat_domain::{Diagnostic, FeatureId, Location, Severity};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::document::{FEATURE_FORMAT_VERSION, Feature};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LoadedFeature {
    pub path: String,
    pub feature: Feature,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FeatureMap {
    pub present: bool,
    pub features: Vec<LoadedFeature>,
    pub problems: Vec<Diagnostic>,
}

impl FeatureMap {
    pub fn get(&self, id: &FeatureId) -> Option<&LoadedFeature> {
        self.features.iter().find(|f| &f.feature.id == id)
    }
}

pub(crate) fn problem(path: &str, message: String) -> Diagnostic {
    Diagnostic {
        severity: Severity::Error,
        message,
        location: Some(Location {
            path: path.to_owned(),
            start: None,
            end: None,
        }),
        help: None,
        fingerprint: None,
    }
}

pub fn load(root: &Path, dir: &str) -> FeatureMap {
    let mut map = FeatureMap::default();
    let Ok(entries) = std::fs::read_dir(root.join(dir)) else {
        return map;
    };
    map.present = true;
    let mut files: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "toml"))
        .filter_map(|e| e.file_name().to_str().map(|n| format!("{dir}/{n}")))
        .collect();
    files.sort();
    for path in files {
        let text = match std::fs::read_to_string(root.join(&path)) {
            Ok(t) => t,
            Err(e) => {
                map.problems
                    .push(problem(&path, format!("cannot read feature file: {e}")));
                continue;
            }
        };
        let feature: Feature = match toml::from_str(&text) {
            Ok(f) => f,
            Err(e) => {
                map.problems
                    .push(problem(&path, format!("invalid feature file: {e}")));
                continue;
            }
        };
        if feature.version != FEATURE_FORMAT_VERSION {
            map.problems.push(problem(
                &path,
                format!(
                    "unsupported version {}; expected {FEATURE_FORMAT_VERSION}",
                    feature.version
                ),
            ));
            continue;
        }
        let stem = Path::new(&path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        if stem != feature.id.as_str() {
            map.problems.push(problem(
                &path,
                format!(
                    "feature id `{}` must match its file name `{stem}.toml`",
                    feature.id
                ),
            ));
            continue;
        }
        map.features.push(LoadedFeature { path, feature });
    }
    map
}

#[derive(Debug)]
pub struct Repository {
    root: std::path::PathBuf,
    files: Vec<String>,
}

impl Repository {
    pub fn scan(root: &Path) -> Self {
        let mut files: Vec<String> = ignore::WalkBuilder::new(root)
            .require_git(false)
            .hidden(false)
            .filter_entry(|e| e.file_name() != ".git")
            .build()
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
            .filter_map(|e| relative(root, e.path()))
            .collect();
        files.sort();
        Self {
            root: root.to_path_buf(),
            files,
        }
    }

    fn matches(&self, pattern: &str) -> Result<bool, String> {
        let glob = Glob::new(pattern)
            .map_err(|e| format!("invalid glob `{pattern}`: {e}"))?
            .compile_matcher();
        Ok(self.files.iter().any(|f| glob.is_match(f)))
    }

    fn read(&self, rel: &str) -> Option<String> {
        let safe = normalize(Path::new(rel))?;
        std::fs::read_to_string(self.root.join(safe)).ok()
    }
}

fn relative(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    let parts: Vec<&str> = rel
        .components()
        .map(|c| c.as_os_str().to_str())
        .collect::<Option<_>>()?;
    Some(parts.join("/"))
}

fn normalize(path: &Path) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(p) => parts.push(p.to_str()?.to_owned()),
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(parts.join("/"))
}

pub fn check_feature(
    repo: &Repository,
    map: &FeatureMap,
    loaded: &LoadedFeature,
) -> Vec<Diagnostic> {
    let feature = &loaded.feature;
    let path = loaded.path.as_str();
    let known: BTreeSet<&FeatureId> = map.features.iter().map(|f| &f.feature.id).collect();
    let mut out = Vec::new();

    for dep in &feature.depends_on {
        if !known.contains(dep) {
            out.push(problem(
                path,
                format!("`{}` depends on unknown feature `{dep}`", feature.id),
            ));
        }
    }
    for (kind, globs) in [
        ("files", &feature.anchors.files),
        ("tests", &feature.anchors.tests),
    ] {
        for pattern in globs {
            match repo.matches(pattern) {
                Ok(true) => {}
                Ok(false) => out.push(problem(
                    path,
                    format!("`{}` anchor {kind} `{pattern}` matches no file", feature.id),
                )),
                Err(message) => out.push(problem(path, message)),
            }
        }
    }
    for anchor in &feature.anchors.contains {
        match repo.read(&anchor.path) {
            Some(text) if text.contains(&anchor.text) => {}
            Some(_) => out.push(problem(
                path,
                format!(
                    "`{}` expects `{}` to contain {:?}",
                    feature.id, anchor.path, anchor.text
                ),
            )),
            None => out.push(problem(
                path,
                format!(
                    "`{}` anchor file `{}` does not exist",
                    feature.id, anchor.path
                ),
            )),
        }
    }
    for machine in &feature.anchors.machines {
        match repo.read(machine) {
            Some(text) => match serde_json::from_str::<serde_json::Value>(&text) {
                Ok(json) => {
                    let report =
                        maat_machines::analyze(&json, &maat_machines::Properties::default());
                    if let Some(f) = report.findings.iter().find(|f| f.blocks()) {
                        out.push(problem(
                            path,
                            format!(
                                "`{}` state machine `{machine}` is invalid: {}: {}",
                                feature.id, f.state, f.message
                            ),
                        ));
                    }
                }
                Err(_) => out.push(problem(
                    path,
                    format!(
                        "`{}` state machine `{machine}` is not valid JSON",
                        feature.id
                    ),
                )),
            },
            None => out.push(problem(
                path,
                format!("`{}` state machine `{machine}` does not exist", feature.id),
            )),
        }
    }
    out
}

pub fn dependency_cycles(map: &FeatureMap) -> Vec<Diagnostic> {
    let graph: BTreeMap<&FeatureId, (&str, &[FeatureId])> = map
        .features
        .iter()
        .map(|f| {
            (
                &f.feature.id,
                (f.path.as_str(), f.feature.depends_on.as_slice()),
            )
        })
        .collect();
    let mut reported = BTreeSet::new();
    let mut out = Vec::new();
    for start in graph.keys() {
        let mut stack = vec![(*start, 0usize)];
        let mut path: Vec<&FeatureId> = vec![start];
        while let Some((node, next)) = stack.pop() {
            let deps = graph.get(node).map_or(&[][..], |(_, d)| *d);
            let Some(dep) = deps.get(next) else {
                path.pop();
                continue;
            };
            stack.push((node, next + 1));
            if dep == *start {
                let mut members: Vec<String> = path.iter().map(ToString::to_string).collect();
                members.sort();
                if reported.insert(members.join(",")) {
                    let file = graph.get(start).map_or("", |(p, _)| *p);
                    let cycle: Vec<String> = path
                        .iter()
                        .map(ToString::to_string)
                        .chain([start.to_string()])
                        .collect();
                    out.push(problem(
                        file,
                        format!("dependency cycle: {}", cycle.join(" -> ")),
                    ));
                }
            } else if graph.contains_key(dep) && !path.contains(&dep) {
                path.push(dep);
                stack.push((dep, 0));
            }
        }
    }
    out
}

pub fn check_all(root: &Path, map: &FeatureMap) -> Vec<Diagnostic> {
    let repo = Repository::scan(root);
    let mut out = map.problems.clone();
    for loaded in &map.features {
        out.extend(check_feature(&repo, map, loaded));
    }
    out.extend(dependency_cycles(map));
    out
}
