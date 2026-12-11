export type PolicyId = string;
export type Digest = string;
export type Assurance =
  | "proven"
  | "bounded_checked"
  | "static_analysis"
  | "tested"
  | "runtime_observed"
  | "agent_assessed"
  | "human_attested";
export type Severity = "note" | "warning" | "error";
export type Outcome = "passed" | "failed" | "skipped" | "unknown" | "error" | "not_applicable";
export type RuleId = string;
export type FeatureId = string;
export type Subject =
  | {
      kind: "git_commit";
      sha: string;
    }
  | {
      digest: Digest;
      kind: "working_tree";
    };
export type PluginId = string;
export type Requirement = "recommended" | "mandatory";

export interface CheckReport {
  results: RuleResult[];
  subject: Subject;
}
export interface RuleResult {
  defined_by: Origin;
  evidence: Evidence;
  last_changed_by: Origin;
  requirement: Requirement;
  stored_at: string;
}
export interface Origin {
  policy: PolicyId;
  source: string;
}
export interface Evidence {
  artifacts?: Artifact[];
  assurance?: Assurance | null;
  diagnostics?: Diagnostic[];
  duration_ms: number;
  id: Digest;
  inputs: Digest;
  outcome: Outcome;
  policy: PolicyRef;
  recorded_at_ms: number;
  reproduce?: Reproduction | null;
  rule: RuleId;
  schema_version: number;
  scope?: Scope;
  signature?: EvidenceSignature | null;
  subject: Subject;
  verifier: VerifierRef;
}
export interface Artifact {
  digest: Digest;
  name: string;
  path: string;
}
export interface Diagnostic {
  fingerprint?: string | null;
  help?: string | null;
  location?: Location | null;
  message: string;
  severity: Severity;
}
export interface Location {
  end?: Position | null;
  path: string;
  start?: Position | null;
}
export interface Position {
  column: number;
  line: number;
}
export interface PolicyRef {
  digest: Digest;
  id: PolicyId;
}
export interface Reproduction {
  command: [string, ...string[]];
  cwd?: string | null;
}
export interface Scope {
  assumptions?: string[];
  bounds?: string | null;
  features?: FeatureId[];
  paths?: string[];
}
export interface EvidenceSignature {
  key: string;
  signature: string;
}
export interface VerifierRef {
  engine?: string | null;
  plugin: PluginId;
  version: string;
}
