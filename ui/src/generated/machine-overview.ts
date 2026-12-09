export type FindingKind =
  "invalid" | "unsupported" | "unreachable" | "dead_end" | "forbidden" | "not_reachable" | "bypass";

export interface Overview {
  report: Report;
  test_paths: TestPath[];
}
export interface Report {
  edges: Edge[];
  finals?: string[];
  findings: Finding[];
  initial?: string | null;
  machine: string;
  states: string[];
}
export interface Edge {
  event: string;
  from: string;
  guard?: string | null;
  to: string;
}
export interface Finding {
  counterexample?: Edge[];
  kind: FindingKind;
  message: string;
  state: string;
}
export interface TestPath {
  covers: Edge;
  steps: Edge[];
}
