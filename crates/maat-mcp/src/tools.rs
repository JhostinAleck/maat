use std::path::PathBuf;

use maat_engine::domain::{GateId, RuleId};
use maat_engine::feature::{DEFAULT_DIR, TouchedFeature, load, touched_by};
use maat_engine::{
    CheckReport, EngineError, EvidenceSource, Explanation, FeatureMapReport, GateReport,
    GateRequest, Selection, Workspace, check, current_subject, evaluate_gate, explain, feature_map,
    today,
};
use schemars::{JsonSchema, schema_for};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RuleOverview {
    pub id: RuleId,
    pub requirement: maat_engine::domain::Requirement,
    pub locked: bool,
    pub plugin: maat_engine::domain::PluginId,
    pub defined_by: String,
    pub last_changed_by: String,
    pub gates: Vec<GateId>,
    pub hooks: Vec<String>,
    pub excluded_paths: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RulesOverview {
    pub rules: Vec<RuleOverview>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TouchedFeatures {
    pub features: Vec<TouchedFeature>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleArgs {
    rule: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckArgs {
    #[serde(default)]
    rules: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GateArgs {
    gate: String,
    #[serde(default = "default_fresh")]
    fresh: bool,
    #[serde(default)]
    base: Option<String>,
}

const fn default_fresh() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct OpenFindings {
    pub tasks: Vec<maat_engine::routines::Task>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MachineArgs {
    machine: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PathsArgs {
    paths: Vec<String>,
}

#[derive(Debug)]
pub struct Outcome {
    pub structured: Option<Value>,
    pub text: String,
    pub is_error: bool,
}

impl Outcome {
    fn ok<T: Serialize>(value: &T) -> Self {
        match serde_json::to_value(value) {
            Ok(structured) => Self {
                text: structured.to_string(),
                structured: Some(structured),
                is_error: false,
            },
            Err(e) => Self::fail(format!("cannot serialize result: {e}")),
        }
    }

    fn fail(text: String) -> Self {
        Self {
            structured: None,
            text,
            is_error: true,
        }
    }
}

#[derive(Debug)]
pub struct UnknownTool(pub String);

#[derive(Debug, Clone)]
pub struct Tools {
    dir: PathBuf,
    maat_exe: Option<PathBuf>,
}

fn output_schema<T: JsonSchema>() -> Value {
    serde_json::to_value(schema_for!(T)).unwrap_or_else(|_| json!({ "type": "object" }))
}

fn tool(
    name: &str,
    title: &str,
    description: &str,
    input: Value,
    output: Value,
    read_only: bool,
) -> Value {
    let mut definition = json!({
        "name": name,
        "title": title,
        "description": description,
        "annotations": {
            "title": title,
            "readOnlyHint": read_only,
            "destructiveHint": false,
            "idempotentHint": true,
            "openWorldHint": false,
        },
    });
    if let Some(obj) = definition.as_object_mut() {
        obj.insert("inputSchema".into(), input);
        obj.insert("outputSchema".into(), output);
    }
    definition
}

fn no_input() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

pub fn definitions() -> Vec<Value> {
    let mut tools = vec![
        tool(
            "maat_check",
            "Run verifications",
            "Run the policy's verifications on the current code, store the evidence and return every result with its diagnostics, location, help and reproduction command. Without `rules`, runs every rule.",
            json!({
                "type": "object",
                "properties": { "rules": { "type": "array", "items": { "type": "string" }, "description": "Rule ids to run; empty runs all." } },
                "additionalProperties": false,
            }),
            output_schema::<CheckReport>(),
            false,
        ),
        tool(
            "maat_explain_rule",
            "Explain a rule",
            "Explain one rule: where it is defined, whether it is locked, its configuration and exceptions, which gates and hooks require it, and its latest result for the current code.",
            json!({
                "type": "object",
                "properties": { "rule": { "type": "string", "description": "Rule id, e.g. architecture.layers." } },
                "required": ["rule"],
                "additionalProperties": false,
            }),
            output_schema::<Explanation>(),
            true,
        ),
        tool(
            "maat_features",
            "List features",
            "Return the feature map: each feature with its owner, risk, anchors, cited rules and status (broken, failing, verified or unverified) for the current code.",
            no_input(),
            output_schema::<FeatureMapReport>(),
            true,
        ),
        tool(
            "maat_features_for_paths",
            "Features affected by paths",
            "Given repository-relative paths you changed or plan to change, return the features whose anchors cover them, so you know which features and rules a change affects.",
            json!({
                "type": "object",
                "properties": { "paths": { "type": "array", "items": { "type": "string" } } },
                "required": ["paths"],
                "additionalProperties": false,
            }),
            output_schema::<TouchedFeatures>(),
            true,
        ),
        tool(
            "maat_gate",
            "Evaluate a gate",
            "Decide whether a gate (e.g. merge) allows the current code. With `fresh` (default true) the gate runs its verifications now and ignores stored evidence. Returns the verdict, each requirement's status, the findings to fix and, with `base`, any policy weakening since that revision. Approving policy changes is not possible through this tool.",
            json!({
                "type": "object",
                "properties": {
                    "gate": { "type": "string" },
                    "fresh": { "type": "boolean", "default": true },
                    "base": { "type": "string", "description": "Git revision to compare policies against, e.g. origin/main." },
                },
                "required": ["gate"],
                "additionalProperties": false,
            }),
            output_schema::<GateReport>(),
            false,
        ),
        tool(
            "maat_findings",
            "Open findings to fix",
            "List the open findings recorded by outer-loop routines (fuzzing, long property tests, conformance) as remediation tasks: the failure, how to reproduce it, the branch to use and the gate to pass. Findings close only when a later routine run no longer reproduces them; nothing here can close or dismiss them.",
            no_input(),
            output_schema::<OpenFindings>(),
            true,
        ),
        tool(
            "maat_machine",
            "Analyze a state machine",
            "Analyze an XState v5 JSON state machine in the repository: states, transitions (with guards), structural findings, and event sequences that cover every transition. Use the sequences to write model-based tests.",
            json!({
                "type": "object",
                "properties": { "machine": { "type": "string", "description": "Repository-relative path, e.g. machines/order.json." } },
                "required": ["machine"],
                "additionalProperties": false,
            }),
            output_schema::<maat_engine::machine::Overview>(),
            true,
        ),
        tool(
            "maat_rules",
            "List rules",
            "List the effective rules that govern this repository: requirement level, whether they are locked, which plugin runs them, where they are defined, which gates and hooks require them, and excluded paths.",
            no_input(),
            output_schema::<RulesOverview>(),
            true,
        ),
    ];
    tools.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    tools
}

fn parse<T: DeserializeOwned>(args: &Value) -> Result<T, Outcome> {
    let args = if args.is_null() {
        json!({})
    } else {
        args.clone()
    };
    serde_json::from_value(args).map_err(|e| Outcome::fail(format!("invalid arguments: {e}")))
}

fn engine<T: Serialize>(result: Result<T, EngineError>) -> Outcome {
    match result {
        Ok(value) => Outcome::ok(&value),
        Err(e) => Outcome::fail(e.to_string()),
    }
}

impl Tools {
    pub const fn new(dir: PathBuf, maat_exe: Option<PathBuf>) -> Self {
        Self { dir, maat_exe }
    }

    pub fn call(&self, name: &str, args: &Value) -> Result<Outcome, UnknownTool> {
        let outcome = match name {
            "maat_rules" => self.rules(args),
            "maat_explain_rule" => self.explain(args),
            "maat_check" => self.check(args),
            "maat_gate" => self.gate(args),
            "maat_features" => self.features(args),
            "maat_features_for_paths" => self.features_for_paths(args),
            "maat_machine" => self.machine(args),
            "maat_findings" => self.findings(args),
            _ => return Err(UnknownTool(name.to_owned())),
        };
        Ok(outcome.unwrap_or_else(|failure| failure))
    }

    fn workspace(&self) -> Result<Workspace, Outcome> {
        Workspace::discover(&self.dir).map_err(|e| Outcome::fail(e.to_string()))
    }

    fn rules(&self, args: &Value) -> Result<Outcome, Outcome> {
        parse::<NoArgs>(args)?;
        let workspace = self.workspace()?;
        let policy = workspace
            .load_policy(today())
            .map_err(|e| Outcome::fail(e.to_string()))?;
        let rules = policy
            .rules
            .values()
            .map(|r| RuleOverview {
                id: r.id.clone(),
                requirement: r.requirement,
                locked: r.locked,
                plugin: r.plugin.clone(),
                defined_by: r.defined_by.source.clone(),
                last_changed_by: r.last_changed_by.source.clone(),
                gates: policy
                    .gates
                    .iter()
                    .filter(|(_, s)| s.contains(&r.id))
                    .map(|(g, _)| g.clone())
                    .collect(),
                hooks: policy
                    .hooks
                    .iter()
                    .filter(|(_, s)| s.contains(&r.id))
                    .map(|(e, _)| e.as_str().to_owned())
                    .collect(),
                excluded_paths: r.excluded_paths(),
            })
            .collect();
        Ok(Outcome::ok(&RulesOverview { rules }))
    }

    fn explain(&self, args: &Value) -> Result<Outcome, Outcome> {
        let args: RuleArgs = parse(args)?;
        let rule = RuleId::new(args.rule).map_err(|e| Outcome::fail(e.to_string()))?;
        let workspace = self.workspace()?;
        Ok(engine((|| {
            let policy = workspace.load_policy(today())?;
            let subject = current_subject(&workspace.root)?;
            explain(&workspace, &policy, &subject, &rule)
        })()))
    }

    fn check(&self, args: &Value) -> Result<Outcome, Outcome> {
        let args: CheckArgs = parse(args)?;
        let selection = if args.rules.is_empty() {
            Selection::All
        } else {
            Selection::Rules(
                args.rules
                    .into_iter()
                    .map(RuleId::new)
                    .collect::<Result<_, _>>()
                    .map_err(|e| Outcome::fail(e.to_string()))?,
            )
        };
        let workspace = self.workspace()?;
        Ok(engine((|| {
            let policy = workspace.load_policy(today())?;
            let subject = current_subject(&workspace.root)?;
            check(
                &workspace,
                &policy,
                &subject,
                &selection,
                self.maat_exe.as_deref(),
            )
        })()))
    }

    fn gate(&self, args: &Value) -> Result<Outcome, Outcome> {
        let args: GateArgs = parse(args)?;
        let gate = GateId::new(args.gate).map_err(|e| Outcome::fail(e.to_string()))?;
        let workspace = self.workspace()?;
        Ok(engine((|| {
            let today = today();
            let policy = workspace.load_policy(today)?;
            let subject = current_subject(&workspace.root)?;
            let source = if args.fresh {
                EvidenceSource::Fresh {
                    maat_exe: self.maat_exe.as_deref(),
                }
            } else {
                EvidenceSource::Store
            };
            let request = GateRequest {
                gate: &gate,
                base: args.base.as_deref(),
                policy_changes_approved: false,
                verification_changes_approved: false,
                source,
            };
            evaluate_gate(&workspace, &policy, &subject, &request, today)
        })()))
    }

    fn features(&self, args: &Value) -> Result<Outcome, Outcome> {
        parse::<NoArgs>(args)?;
        let workspace = self.workspace()?;
        Ok(engine((|| {
            let policy = workspace.load_policy(today())?;
            let subject = current_subject(&workspace.root)?;
            feature_map(&workspace, &policy, &subject)
        })()))
    }

    fn features_for_paths(&self, args: &Value) -> Result<Outcome, Outcome> {
        let args: PathsArgs = parse(args)?;
        let workspace = self.workspace()?;
        let map = load(&workspace.root, DEFAULT_DIR);
        Ok(Outcome::ok(&TouchedFeatures {
            features: touched_by(&map, &args.paths),
        }))
    }

    fn machine(&self, args: &Value) -> Result<Outcome, Outcome> {
        let args: MachineArgs = parse(args)?;
        let workspace = self.workspace()?;
        let safe = std::path::Path::new(&args.machine).components().all(|c| {
            matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        });
        if !safe {
            return Err(Outcome::fail(format!(
                "`machine` {:?} must be a path inside the repository",
                args.machine
            )));
        }
        let text = std::fs::read_to_string(workspace.root.join(&args.machine))
            .map_err(|e| Outcome::fail(format!("cannot read {}: {e}", args.machine)))?;
        let json: Value = serde_json::from_str(&text)
            .map_err(|e| Outcome::fail(format!("{} is not valid JSON: {e}", args.machine)))?;
        Ok(Outcome::ok(&maat_engine::machine::overview(&json)))
    }

    fn findings(&self, args: &Value) -> Result<Outcome, Outcome> {
        parse::<NoArgs>(args)?;
        let workspace = self.workspace()?;
        let policy = workspace
            .load_policy(today())
            .map_err(|e| Outcome::fail(e.to_string()))?;
        let ledger =
            maat_engine::load_ledger(&workspace).map_err(|e| Outcome::fail(e.to_string()))?;
        let gate = policy
            .gates
            .keys()
            .find(|g| g.as_str() == "merge")
            .or_else(|| policy.gates.keys().next());
        let gate = gate.map_or_else(|| "merge".to_owned(), ToString::to_string);
        let tasks = ledger
            .findings
            .values()
            .filter(|f| {
                f.status == maat_engine::routines::Status::Open
                    && f.kind == maat_engine::routines::Kind::Violation
            })
            .map(|f| {
                let action = maat_engine::routines::Action::Dispatch {
                    fingerprint: f.fingerprint.clone(),
                };
                maat_engine::routines::task(f, &action, &gate)
            })
            .collect();
        Ok(Outcome::ok(&OpenFindings { tasks }))
    }
}
