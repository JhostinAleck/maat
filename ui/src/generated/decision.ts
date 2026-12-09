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

export interface Decision {
  approval_reasons?: string[];
  gate: GateId;
  rejected_evidence?: Digest[];
  results: RequirementResult[];
  subject: Subject;
  verdict: Verdict;
}
