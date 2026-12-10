export type RuleId = string;
export type Requirement = "recommended" | "mandatory";

export interface PolicyView {
  editable: boolean;
  file: string;
  rules: RuleView[];
}
export interface RuleView {
  defined_by: string;
  exceptions: ExceptionView[];
  id: RuleId;
  last_changed_by: string;
  locked: boolean;
  plugin: string;
  requirement: Requirement;
}
export interface ExceptionView {
  expired: boolean;
  expires: string;
  paths: string[];
  reason: string;
  source: string;
}
