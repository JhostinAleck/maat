import type { Overview } from "../generated/machine-overview";
import { useMessages } from "../i18n/context";
import { NODE_HEIGHT, NODE_WIDTH, edgeKey, layout, type PlacedEdge } from "./layout";

function geometry(e: PlacedEdge, stack: number) {
  const sx = e.from.x + NODE_WIDTH;
  const sy = e.from.y + NODE_HEIGHT / 2;
  const tx = e.to.x;
  const ty = e.to.y + NODE_HEIGHT / 2;
  if (e.from.id === e.to.id) {
    const x = e.from.x + NODE_WIDTH / 2;
    const y = e.from.y;
    return {
      d: `M ${String(x - 15)} ${String(y)} C ${String(x - 25)} ${String(y - 30)}, ${String(x + 25)} ${String(y - 30)}, ${String(x + 15)} ${String(y)}`,
      lx: x,
      ly: y - 26 - stack * 13,
      anchor: "middle" as const,
    };
  }
  if (tx <= sx) {
    const bx = Math.min(e.from.x, e.to.x) - 30;
    const fy = e.from.y + NODE_HEIGHT;
    const ty2 = e.to.y + NODE_HEIGHT;
    return {
      d: `M ${String(e.from.x + 20)} ${String(fy)} C ${String(bx)} ${String(fy + 40)}, ${String(bx)} ${String(ty2 + 40)}, ${String(e.to.x + 20)} ${String(ty2)}`,
      lx: e.to.x + 24,
      ly: ty2 + 14 + stack * 13,
      anchor: "start" as const,
    };
  }
  const mx = (sx + tx) / 2;
  return {
    d: `M ${String(sx)} ${String(sy)} C ${String(mx)} ${String(sy)}, ${String(mx)} ${String(ty)}, ${String(tx)} ${String(ty)}`,
    lx: tx - 8,
    ly: ty - 8 - stack * 13,
    anchor: "end" as const,
  };
}

function labelStacks(edges: PlacedEdge[]): number[] {
  const seen = new Map<string, number>();
  return edges.map((e) => {
    const backward = e.to.x <= e.from.x + NODE_WIDTH && e.from.id !== e.to.id;
    const key = `${e.to.id}|${backward ? "b" : e.from.id === e.to.id ? "s" : "f"}`;
    const n = seen.get(key) ?? 0;
    seen.set(key, n + 1);
    return n;
  });
}

export function MachineDiagram({ path, overview }: { path: string; overview: Overview }) {
  const t = useMessages();
  const placed = layout(overview);
  const { report } = overview;
  const stacks = labelStacks(placed.edges);
  return (
    <section aria-label={t.machines.title(path)}>
      <h2>{t.machines.title(path)}</h2>
      <p className="muted">
        {t.machines.summary(report.states.length, report.edges.length, overview.test_paths.length)}
      </p>
      <div className="diagram">
        <svg
          viewBox={`0 -40 ${String(placed.width)} ${String(placed.height + 80)}`}
          style={{ width: "100%", minWidth: Math.min(placed.width, 720), height: "auto" }}
          role="img"
          aria-label={t.machines.diagramLabel(report.machine)}
        >
          <defs>
            <marker
              id="arrow"
              viewBox="0 0 10 10"
              refX="9"
              refY="5"
              markerWidth="7"
              markerHeight="7"
              orient="auto-start-reverse"
            >
              <path d="M 0 0 L 10 5 L 0 10 z" className="arrowhead" />
            </marker>
          </defs>
          {placed.edges.map((e, i) => {
            const g = geometry(e, stacks[i] ?? 0);
            return (
              <g key={edgeKey(e.edge)} className="transition" data-covered={e.coverage > 0}>
                <path d={g.d} markerEnd="url(#arrow)" />
                <text x={g.lx} y={g.ly} textAnchor={g.anchor}>
                  {e.edge.event}
                  {e.edge.guard ? ` [${e.edge.guard}]` : ""}
                </text>
              </g>
            );
          })}
          {placed.states.map((s) => (
            <g
              key={s.id}
              className="state"
              data-final={s.final}
              data-problem={s.problem}
              data-initial={s.initial}
            >
              <rect x={s.x} y={s.y} width={NODE_WIDTH} height={NODE_HEIGHT} rx={10} />
              {s.final ? (
                <rect
                  x={s.x + 4}
                  y={s.y + 4}
                  width={NODE_WIDTH - 8}
                  height={NODE_HEIGHT - 8}
                  rx={7}
                />
              ) : null}
              <text x={s.x + NODE_WIDTH / 2} y={s.y + NODE_HEIGHT / 2 + 5} textAnchor="middle">
                {s.id}
              </text>
            </g>
          ))}
        </svg>
      </div>
      {report.findings.length > 0 ? (
        <ul>
          {report.findings.map((f, i) => (
            <li key={i} data-severity={f.kind === "unsupported" ? "warning" : "error"}>
              <code>{f.state}</code>: {f.message}
            </li>
          ))}
        </ul>
      ) : null}
      <table>
        <caption className="muted">{t.machines.transitions}</caption>
        <thead>
          <tr>
            <th scope="col">{t.machines.columns.from}</th>
            <th scope="col">{t.machines.columns.event}</th>
            <th scope="col">{t.machines.columns.to}</th>
            <th scope="col">{t.machines.columns.coverage}</th>
          </tr>
        </thead>
        <tbody>
          {placed.edges.map((e) => (
            <tr key={edgeKey(e.edge)}>
              <td>
                <code>{e.edge.from}</code>
              </td>
              <td>
                <code>{e.edge.event}</code>
                {e.edge.guard ? <span className="muted"> [{e.edge.guard}]</span> : null}
              </td>
              <td>
                <code>{e.edge.to}</code>
              </td>
              <td>{t.machines.coverage(e.coverage)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}
