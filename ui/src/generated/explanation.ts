export type GateId = string;
export type HookEvent = "commit.before" | "merge.before";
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
export type PolicyId = string;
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
export type Isolation = "sandbox" | "sandbox_if_available" | "none";
export type Date = string;
export type Requirement = "recommended" | "mandatory";

export interface Explanation {
  gates: GateId[];
  hooks: HookEvent[];
  latest?: Evidence | null;
  plugin: ResolvedPlugin;
  rule: ResolvedRule;
  subject: Subject;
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
export interface ResolvedPlugin {
  origin: Origin;
  spec: PluginSpec;
}
export interface Origin {
  policy: PolicyId;
  source: string;
}
export interface PluginSpec {
  command: [string, ...string[]];
  env?: string[];
  isolation?: Isolation;
  network?: boolean;
  read?: string[];
  timeout_ms?: number | null;
  write?: string[];
}
export interface ResolvedRule {
  config: unknown;
  defined_by: Origin;
  digest: Digest;
  exceptions: ResolvedException[];
  expired_exceptions: ResolvedException[];
  id: RuleId;
  last_changed_by: Origin;
  locked: boolean;
  plugin: PluginId;
  requirement: Requirement;
}
export interface ResolvedException {
  expires: Date;
  origin: Origin;
  paths: string[];
  reason: string;
}
