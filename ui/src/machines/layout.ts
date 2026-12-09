import type { Edge, Overview } from "../generated/machine-overview";

export const NODE_WIDTH = 160;
export const NODE_HEIGHT = 40;
const GAP_X = 110;
const GAP_Y = 36;
const MARGIN = 20;

export interface PlacedState {
  id: string;
  width: number;
  x: number;
  y: number;
  initial: boolean;
  final: boolean;
  problem: boolean;
}

export interface PlacedEdge {
  edge: Edge;
  from: PlacedState;
  to: PlacedState;
  coverage: number;
}

export interface Layout {
  states: PlacedState[];
  edges: PlacedEdge[];
  width: number;
  height: number;
}

export const edgeKey = (e: Edge): string => `${e.from}|${e.event}|${e.to}|${e.guard ?? ""}`;

function depths(overview: Overview): Map<string, number> {
  const { report } = overview;
  const depth = new Map<string, number>();
  const initial = report.initial ?? report.states[0];
  if (initial === undefined) return depth;
  depth.set(initial, 0);
  const queue = [initial];
  for (let current = queue.shift(); current !== undefined; current = queue.shift()) {
    const d = depth.get(current) ?? 0;
    for (const e of report.edges) {
      if (e.from === current && !depth.has(e.to)) {
        depth.set(e.to, d + 1);
        queue.push(e.to);
      }
    }
  }
  const deepest = Math.max(0, ...depth.values());
  for (const s of report.states) if (!depth.has(s)) depth.set(s, deepest + 1);
  return depth;
}

export function layout(overview: Overview): Layout {
  const { report } = overview;
  const finals = new Set(report.finals ?? []);
  const problems = new Set(report.findings.map((f) => f.state));
  const depth = depths(overview);
  const columns = new Map<number, string[]>();
  for (const s of [...report.states].sort()) {
    const d = depth.get(s) ?? 0;
    columns.set(d, [...(columns.get(d) ?? []), s]);
  }
  const widthOf = (id: string) => Math.max(NODE_WIDTH, Math.ceil(id.length * 7.4) + 24);
  const columnWidth = new Map<number, number>();
  for (const [d, column] of columns) columnWidth.set(d, Math.max(...column.map(widthOf)));
  const columnX = new Map<number, number>();
  let cursor = MARGIN;
  for (const d of [...columns.keys()].sort((a, b) => a - b)) {
    columnX.set(d, cursor);
    cursor += (columnWidth.get(d) ?? NODE_WIDTH) + GAP_X;
  }
  const placed = new Map<string, PlacedState>();
  for (const [d, column] of columns) {
    column.forEach((id, row) => {
      placed.set(id, {
        id,
        width: widthOf(id),
        x: columnX.get(d) ?? MARGIN,
        y: MARGIN + row * (NODE_HEIGHT + GAP_Y),
        initial: id === report.initial,
        final: finals.has(id),
        problem: problems.has(id),
      });
    });
  }
  const coverage = new Map<string, number>();
  for (const path of overview.test_paths)
    for (const step of path.steps)
      coverage.set(edgeKey(step), (coverage.get(edgeKey(step)) ?? 0) + 1);
  const edges: PlacedEdge[] = [];
  for (const edge of report.edges) {
    const from = placed.get(edge.from);
    const to = placed.get(edge.to);
    if (from && to) edges.push({ edge, from, to, coverage: coverage.get(edgeKey(edge)) ?? 0 });
  }
  const states = [...placed.values()];
  const width = Math.max(0, ...states.map((s) => s.x + s.width)) + MARGIN;
  const height = Math.max(0, ...states.map((s) => s.y + NODE_HEIGHT)) + MARGIN;
  return { states, edges, width, height };
}
