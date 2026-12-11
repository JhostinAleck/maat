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
export type RuleId = string;
export type Requirement = "recommended" | "mandatory";
export type PluginId = string;
export type GateId = string;
export type HookEvent = "commit.before" | "merge.before";
export type ProtectedChanges = "weakening" | "any";

export interface PolicyEditResult {
  applied: boolean;
  descriptions: string[];
  errors: string[];
  valid: boolean;
  weakenings: Weakening[];
}
