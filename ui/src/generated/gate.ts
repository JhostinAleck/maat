export type GateId = string;
export type Requirement = "recommended" | "mandatory";
export type RuleId = string;

export interface GateSpec {
  id: GateId;
  requires: GateRequirement[];
}
export interface GateRequirement {
  accept_non_deterministic?: boolean;
  requirement: Requirement;
  rule: RuleId;
}
