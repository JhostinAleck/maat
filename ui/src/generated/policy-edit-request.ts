export type PolicyChange =
  | {
      op: "set_requirement";
      requirement: Requirement;
      rule: RuleId;
    }
  | {
      expires: Date;
      op: "add_exception";
      paths: string[];
      reason: string;
      rule: RuleId;
    };
export type Requirement = "recommended" | "mandatory";
export type RuleId = string;
export type Date = string;

export interface PolicyEditRequest {
  changes: PolicyChange[];
}
