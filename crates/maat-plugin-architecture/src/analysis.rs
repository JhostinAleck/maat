use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use globset::{Glob, GlobSet, GlobSetBuilder};
use maat_domain::{Assurance, Diagnostic, Location, Outcome, Position, Scope, Severity};
use maat_protocol::{PROTOCOL_VERSION, VerifyRequest, VerifyResponse};
use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;

use crate::config::LayersConfig;

pub const ENGINE: &str = "oxc 0.162.0";
const EXTENSIONS: [&str; 8] = ["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"];

struct Layers {
    names: Vec<String>,
    sets: Vec<GlobSet>,
}

impl Layers {
    fn of(&self, path: &str) -> Option<&str> {
        self.sets
            .iter()
            .position(|set| set.is_match(path))
            .and_then(|i| self.names.get(i))
            .map(String::as_str)
    }
}

fn glob_set(patterns: &[String]) -> Result<GlobSet, String> {
    let mut builder = GlobSetBuilder::new();
    for pattern in patterns {
        let glob = Glob::new(pattern).map_err(|e| format!("invalid glob `{pattern}`: {e}"))?;
        builder.add(glob);
    }
    builder.build().map_err(|e| e.to_string())
}

fn response(outcome: Outcome, scope: Scope, diagnostics: Vec<Diagnostic>) -> VerifyResponse {
    VerifyResponse {
        protocol: PROTOCOL_VERSION,
        version: env!("CARGO_PKG_VERSION").to_owned(),
        engine: Some(ENGINE.to_owned()),
        outcome,
        assurance: Assurance::StaticAnalysis,
        scope,
        diagnostics,
    }
}

fn plain(severity: Severity, message: String) -> Diagnostic {
    Diagnostic {
        severity,
        message,
        location: None,
        help: None,
        fingerprint: None,
    }
}

fn config_error(message: String) -> VerifyResponse {
    response(
        Outcome::Error,
        Scope::default(),
        vec![plain(Severity::Error, message)],
    )
}

pub fn verify(request: &VerifyRequest) -> VerifyResponse {
    if request.protocol != PROTOCOL_VERSION {
        return config_error(format!(
            "unsupported protocol {}; this plugin speaks {PROTOCOL_VERSION}",
            request.protocol
        ));
    }
    let config: LayersConfig = match serde_json::from_value(request.config.clone()) {
        Ok(c) => c,
        Err(e) => {
            return config_error(format!("invalid configuration for `{}`: {e}", request.rule));
        }
    };
    if let Err(message) = config.validate() {
        return config_error(message);
    }
    match Analysis::new(request, &config) {
        Ok(analysis) => analysis.run(),
        Err(message) => config_error(message),
    }
}

struct Analysis<'a> {
    root: PathBuf,
    config: &'a LayersConfig,
    layers: Layers,
    exclude: GlobSet,
    scope_paths: Vec<String>,
}

#[derive(Default)]
struct Findings {
    violations: Vec<Diagnostic>,
    inconclusive: Vec<Diagnostic>,
    notes: Vec<Diagnostic>,
}

impl<'a> Analysis<'a> {
    fn new(request: &VerifyRequest, config: &'a LayersConfig) -> Result<Self, String> {
        let mut names = Vec::new();
        let mut sets = Vec::new();
        let mut scope_paths = Vec::new();
        for (name, patterns) in &config.layers {
            let patterns = patterns.clone().into_vec();
            sets.push(glob_set(&patterns)?);
            scope_paths.extend(patterns);
            names.push(name.clone());
        }
        Ok(Self {
            root: PathBuf::from(&request.root),
            config,
            layers: Layers { names, sets },
            exclude: glob_set(&request.exclude)?,
            scope_paths,
        })
    }

    fn run(self) -> VerifyResponse {
        let files = match self.source_files() {
            Ok(files) => files,
            Err(message) => return config_error(message),
        };
        let mut findings = Findings::default();
        for (rel, layer) in &files {
            self.check_file(rel, layer, &mut findings);
        }
        let scope = Scope {
            paths: self.scope_paths.clone(),
            ..Scope::default()
        };
        let outcome = if !findings.violations.is_empty() {
            Outcome::Failed
        } else if !findings.inconclusive.is_empty() {
            Outcome::Unknown
        } else {
            Outcome::Passed
        };
        let mut diagnostics = findings.violations;
        diagnostics.extend(findings.inconclusive);
        diagnostics.extend(findings.notes);
        response(outcome, scope, diagnostics)
    }

    fn source_files(&self) -> Result<BTreeMap<String, String>, String> {
        let mut files = BTreeMap::new();
        for entry in ignore::WalkBuilder::new(&self.root)
            .require_git(false)
            .build()
        {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            let is_source = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| EXTENSIONS.contains(&e));
            if !is_source || !entry.file_type().is_some_and(|t| t.is_file()) {
                continue;
            }
            let Some(rel) = relative(&self.root, path) else {
                continue;
            };
            if self.exclude.is_match(&rel) {
                continue;
            }
            if let Some(layer) = self.layers.of(&rel) {
                files.insert(rel, layer.to_owned());
            }
        }
        Ok(files)
    }

    fn check_file(&self, rel: &str, layer: &str, findings: &mut Findings) {
        let path = self.root.join(rel);
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                findings.inconclusive.push(at(
                    rel,
                    None,
                    Severity::Error,
                    format!("cannot read file: {e}"),
                ));
                return;
            }
        };
        let source_type = SourceType::from_path(&path).unwrap_or_default();
        let allocator = Allocator::default();
        let parsed = Parser::new(&allocator, &text, source_type).parse();
        if parsed.fatal_error || !parsed.diagnostics.is_empty() {
            findings.inconclusive.push(at(
                rel,
                None,
                Severity::Error,
                "file does not parse; its imports cannot be verified".into(),
            ));
            return;
        }
        let lines = LineIndex::new(&text);
        let mut requests: Vec<(String, u32)> = parsed
            .module_record
            .requested_modules
            .iter()
            .flat_map(|(specifier, uses)| {
                uses.iter()
                    .map(move |u| (specifier.to_string(), u.span.start))
            })
            .collect();
        for dynamic in &parsed.module_record.dynamic_imports {
            let start = dynamic.module_request.start as usize;
            let end = dynamic.module_request.end as usize;
            match text.get(start..end).and_then(string_literal) {
                Some(specifier) => requests.push((specifier, dynamic.module_request.start)),
                None if self.config.ignore_dynamic_imports => {}
                None => findings.inconclusive.push(at(
                    rel,
                    Some(lines.position(dynamic.span.start)),
                    Severity::Warning,
                    "dynamic import with a computed specifier cannot be verified".into(),
                )),
            }
        }
        requests.sort();
        for (specifier, offset) in requests {
            self.check_import(rel, layer, &specifier, lines.position(offset), findings);
        }
    }

    fn check_import(
        &self,
        rel: &str,
        layer: &str,
        specifier: &str,
        pos: Position,
        findings: &mut Findings,
    ) {
        if specifier.starts_with("./") || specifier.starts_with("../") {
            let Some(target) = self.resolve_relative(rel, specifier) else {
                findings.notes.push(at(
                    rel,
                    Some(pos),
                    Severity::Note,
                    format!("cannot resolve `{specifier}`; not checked"),
                ));
                return;
            };
            let Some(target_layer) = self.layers.of(&target) else {
                return;
            };
            if target_layer == layer || self.allowed(layer, target_layer) {
                return;
            }
            let allowed = self.allowed_list(layer);
            let mut d = at(
                rel,
                Some(pos),
                Severity::Error,
                format!(
                    "layer `{layer}` must not depend on layer `{target_layer}` (imports `{target}`)"
                ),
            );
            d.help = Some(format!(
                "`{layer}` may depend on: {allowed}. Depend on an abstraction in an allowed layer, or change the policy."
            ));
            d.fingerprint = Some(format!("{rel}->{target}"));
            findings.violations.push(d);
        } else {
            let package = package_name(specifier);
            let denied = self
                .config
                .deny_packages
                .get(layer)
                .is_some_and(|set| set.contains(package));
            if denied {
                let mut d = at(
                    rel,
                    Some(pos),
                    Severity::Error,
                    format!("layer `{layer}` must not import package `{package}`"),
                );
                d.help = Some(format!(
                    "Move the use of `{package}` to a layer that is allowed to use it."
                ));
                d.fingerprint = Some(format!("{rel}->{package}"));
                findings.violations.push(d);
            }
        }
    }

    fn allowed(&self, from: &str, to: &str) -> bool {
        self.config
            .allow
            .get(from)
            .is_some_and(|set| set.contains(to))
    }

    fn allowed_list(&self, from: &str) -> String {
        match self.config.allow.get(from) {
            Some(set) if !set.is_empty() => set
                .iter()
                .map(|l| format!("`{l}`"))
                .collect::<Vec<_>>()
                .join(", "),
            _ => "no other layer".into(),
        }
    }

    fn resolve_relative(&self, from: &str, specifier: &str) -> Option<String> {
        let base = Path::new(from).parent().unwrap_or_else(|| Path::new(""));
        let joined = normalize(&base.join(specifier))?;
        let stem = joined
            .strip_suffix(".js")
            .or_else(|| joined.strip_suffix(".jsx"));
        let mut candidates = vec![joined.clone()];
        if let Some(stem) = stem {
            candidates.extend(["ts", "tsx"].iter().map(|e| format!("{stem}.{e}")));
        }
        candidates.extend(EXTENSIONS.iter().map(|e| format!("{joined}.{e}")));
        candidates.extend(EXTENSIONS.iter().map(|e| format!("{joined}/index.{e}")));
        candidates.into_iter().find(|c| self.root.join(c).is_file())
    }
}

fn at(path: &str, start: Option<Position>, severity: Severity, message: String) -> Diagnostic {
    Diagnostic {
        severity,
        message,
        location: Some(Location {
            path: path.to_owned(),
            start,
            end: None,
        }),
        help: None,
        fingerprint: None,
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

fn package_name(specifier: &str) -> &str {
    let mut segments = specifier.splitn(3, '/');
    let first = segments.next().unwrap_or(specifier);
    if first.starts_with('@') {
        let len = first.len() + segments.next().map_or(0, |s| s.len() + 1);
        &specifier[..len]
    } else {
        first
    }
}

fn string_literal(source: &str) -> Option<String> {
    let trimmed = source.trim();
    let quote = trimmed.chars().next()?;
    if !matches!(quote, '"' | '\'' | '`') || !trimmed.ends_with(quote) || trimmed.len() < 2 {
        return None;
    }
    let inner = &trimmed[1..trimmed.len() - 1];
    if inner.contains('\\') || (quote == '`' && inner.contains("${")) {
        return None;
    }
    Some(inner.to_owned())
}

struct LineIndex {
    starts: Vec<usize>,
    text_len: usize,
    text: String,
}

impl LineIndex {
    fn new(text: &str) -> Self {
        let mut starts = vec![0];
        starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        Self {
            starts,
            text_len: text.len(),
            text: text.to_owned(),
        }
    }

    fn position(&self, offset: u32) -> Position {
        let offset = (offset as usize).min(self.text_len);
        let line = self
            .starts
            .partition_point(|&s| s <= offset)
            .saturating_sub(1);
        let line_start = self.starts.get(line).copied().unwrap_or(0);
        let column = self
            .text
            .get(line_start..offset)
            .map_or(0, |s| s.chars().count());
        Position {
            line: u32::try_from(line + 1).unwrap_or(u32::MAX),
            column: u32::try_from(column + 1).unwrap_or(u32::MAX),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_names() {
        assert_eq!(package_name("pg"), "pg");
        assert_eq!(package_name("pg/lib/x"), "pg");
        assert_eq!(package_name("@scope/pkg/deep"), "@scope/pkg");
        assert_eq!(package_name("@scope"), "@scope");
    }

    #[test]
    fn string_literals() {
        assert_eq!(string_literal("'./a'").as_deref(), Some("./a"));
        assert_eq!(string_literal("`./a`").as_deref(), Some("./a"));
        assert_eq!(string_literal("`./${x}`"), None);
        assert_eq!(string_literal("name"), None);
    }

    #[test]
    fn normalization() {
        assert_eq!(
            normalize(Path::new("src/a/../b/./c")).as_deref(),
            Some("src/b/c")
        );
        assert_eq!(normalize(Path::new("../outside")), None);
    }

    #[test]
    fn positions_are_one_based() {
        let idx = LineIndex::new("ab\ncd");
        assert_eq!(idx.position(0), Position { line: 1, column: 1 });
        assert_eq!(idx.position(4), Position { line: 2, column: 2 });
    }
}
