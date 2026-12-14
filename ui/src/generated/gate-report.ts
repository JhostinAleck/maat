export type GateId = string;
export type Digest = string;
export type RequirementResult = {
  accept_non_deterministic: boolean;
  requirement: Requirement;
  rule: RuleId;
} & RequirementResult1;
export type Requirement = "recommended" | "mandatory";
export type RuleId = string;
export type RequirementResult1 =
  | {
      evidence: Digest[];
      status: "satisfied";
    }
  | {
      evidence: Digest[];
      status: "violated";
    }
  | {
      evidence: Digest[];
      status: "untrusted";
    }
  | {
      evidence: Digest[];
      status: "inconclusive";
    }
  | {
      status: "missing";
    };
export type Subject =
  | {
      kind: "git_commit";
      sha: string;
    }
  | {
      digest: Digest;
      kind: "working_tree";
    };
export type Verdict = "allow" | "block" | "require_approval" | "require_verification";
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
export type FeatureId = string;
export type PluginId = string;
export type ProtectedChange =
  | {
      kind: "changed";
      path: string;
      reason: string;
    }
  | {
      from: string;
      kind: "moved_out";
      reason: string;
      to: string;
    }
  | {
      kind: "skip_added";
      line: string;
      path: string;
      reason: string;
    }
  | {
      added: number;
      kind: "tests_removed";
      paths: string[];
      reason: string;
      removed: number;
    }
  | {
      added: number;
      kind: "assertions_removed";
      paths: string[];
      reason: string;
      removed: number;
    }
  | {
      after: string[];
      before: string[];
      kind: "expected_changed";
      path: string;
      reason: string;
    }
  | {
      kind: "snapshot_changed";
      path: string;
      reason: string;
    };
export type Weakening =
  | {
      kind: "rule_removed";
      rule: RuleId;
    }
  | {
      from: Requirement;
      kind: "requirement_lowered";
      rule: RuleId;
      to: Requirement;
    }
  | {
      kind: "rule_unlocked";
      rule: RuleId;
    }
  | {
      from: PluginId;
      kind: "rule_plugin_changed";
      rule: RuleId;
      to: PluginId;
    }
  | {
      kind: "rule_config_changed";
      rule: RuleId;
    }
  | {
      kind: "exception_added";
      paths: string[];
      reason: string;
      rule: RuleId;
    }
  | {
      kind: "plugin_changed";
      plugin: PluginId;
    }
  | {
      kind: "plugin_removed";
      plugin: PluginId;
    }
  | {
      gate: GateId;
      kind: "gate_removed";
    }
  | {
      gate: GateId;
      kind: "gate_requirement_removed";
      rule: RuleId;
    }
  | {
      event: HookEvent;
      kind: "hook_rule_removed";
      rule: RuleId;
    }
  | {
      changes: ProtectedChanges;
      kind: "protection_relaxed";
      paths: string[];
    }
  | {
      kind: "signatures_no_longer_required";
    }
  | {
      key: string;
      kind: "signer_trusted";
    };
export type HookEvent = "commit.before" | "merge.before";
export type ProtectedChanges = "weakening" | "any";

export interface GateReport {
  decision: Decision;
  findings?: Evidence[];
  fresh: boolean;
  policy_changes_approved: boolean;
  protected_changes?: ProtectedChange[];
  rejected_evidence_files?: string[];
  verification_changes_approved: boolean;
  weakenings?: Weakening[];
}
export interface Decision {
  approval_reasons?: string[];
  gate: GateId;
  rejected_evidence?: Digest[];
  results: RequirementResult[];
  subject: Subject;
  verdict: Verdict;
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
