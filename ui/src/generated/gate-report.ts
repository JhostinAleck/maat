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
    };
export type PluginId = string;
export type HookEvent = "commit.before" | "merge.before";

export interface GateReport {
  decision: Decision;
  fresh: boolean;
  policy_changes_approved: boolean;
  rejected_evidence_files?: string[];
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
