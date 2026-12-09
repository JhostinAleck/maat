export type FeatureId = string;
export type Risk = "low" | "medium" | "high" | "critical";
export type RuleId = string;
export type Severity = "note" | "warning" | "error";
export type Digest = string;
export type Outcome = "passed" | "failed" | "skipped" | "unknown" | "error" | "not_applicable";
export type FeatureStatus = "broken" | "failing" | "verified" | "unverified";
export type Subject =
  | {
      kind: "git_commit";
      sha: string;
    }
  | {
      digest: Digest;
      kind: "working_tree";
    };

export interface FeatureMapReport {
  features: FeatureReport[];
  problems?: Diagnostic[];
  subject: Subject;
}
export interface FeatureReport {
  feature: Feature;
  path: string;
  problems?: Diagnostic[];
  rules: FeatureRule[];
  status: FeatureStatus;
}
export interface Feature {
  actors?: string[];
  anchors?: Anchors;
  depends_on?: FeatureId[];
  description?: string | null;
  id: FeatureId;
  owner?: string | null;
  risk?: Risk | null;
  rules?: RuleId[];
  title: string;
  version: number;
}
export interface Anchors {
  contains?: TextAnchor[];
  files?: string[];
  machines?: string[];
  tests?: string[];
}
export interface TextAnchor {
  path: string;
  text: string;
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
export interface FeatureRule {
  defined: boolean;
  diagnostics?: Diagnostic[];
  evidence?: Digest | null;
  outcome?: Outcome | null;
  rule: RuleId;
}
