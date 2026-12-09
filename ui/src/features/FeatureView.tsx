import type { Diagnostic, FeatureReport } from "../generated/feature-map";
import { useMessages } from "../i18n/context";
import { href } from "../routing/route";
import { featureTone } from "./tone";

function where(d: Diagnostic): string {
  const loc = d.location;
  if (!loc) return "";
  return loc.start
    ? `${loc.path}:${String(loc.start.line)}:${String(loc.start.column)} `
    : `${loc.path} `;
}

function Problems({ items, title }: { items: Diagnostic[]; title: string }) {
  if (items.length === 0) return null;
  return (
    <section>
      <h2>{title}</h2>
      <ul>
        {items.map((d, i) => (
          <li key={i} data-severity={d.severity}>
            {d.message}
          </li>
        ))}
      </ul>
    </section>
  );
}

export function FeatureView({ report }: { report: FeatureReport }) {
  const t = useMessages();
  const { feature } = report;
  const anchors = feature.anchors;
  const anchorList = [
    ...(anchors?.files ?? []),
    ...(anchors?.tests ?? []),
    ...(anchors?.machines ?? []),
    ...(anchors?.contains ?? []).map((c) => `${c.path} ∋ "${c.text}"`),
  ];
  return (
    <article aria-labelledby="feature-title">
      <p>
        <a href={href({ kind: "features" })}>← {t.features.back}</a>
      </p>
      <h1 id="feature-title">{feature.title}</h1>
      <p>
        <span className="badge" data-tone={featureTone[report.status]} role="status">
          {t.featureStatus[report.status]}
        </span>{" "}
        <code>{feature.id}</code>
      </p>
      {feature.description ? <p>{feature.description}</p> : null}
      <dl>
        {feature.owner ? (
          <>
            <dt>{t.features.columns.owner}</dt>
            <dd>{feature.owner}</dd>
          </>
        ) : null}
        {feature.risk ? (
          <>
            <dt>{t.features.columns.risk}</dt>
            <dd>{t.risk[feature.risk]}</dd>
          </>
        ) : null}
        {feature.actors && feature.actors.length > 0 ? (
          <>
            <dt>{t.features.actors}</dt>
            <dd>{feature.actors.join(", ")}</dd>
          </>
        ) : null}
        {feature.depends_on && feature.depends_on.length > 0 ? (
          <>
            <dt>{t.features.dependsOn}</dt>
            <dd>
              {feature.depends_on.map((id, i) => (
                <span key={id}>
                  {i > 0 ? ", " : ""}
                  <a href={href({ kind: "feature", id })}>{id}</a>
                </span>
              ))}
            </dd>
          </>
        ) : null}
      </dl>
      <section>
        <h2>{t.features.rules}</h2>
        <ul>
          {report.rules.map((r) => (
            <li key={r.rule}>
              <code>{r.rule}</code>:{" "}
              {!r.defined
                ? t.features.undefinedRule
                : r.outcome
                  ? t.outcome[r.outcome]
                  : t.features.noEvidence}
              {r.diagnostics && r.diagnostics.length > 0 ? (
                <ul>
                  {r.diagnostics.map((d, i) => (
                    <li key={i} data-severity={d.severity}>
                      <code>{where(d)}</code>
                      {d.message}
                      {d.help ? <div className="muted">{d.help}</div> : null}
                    </li>
                  ))}
                </ul>
              ) : null}
            </li>
          ))}
        </ul>
      </section>
      {anchorList.length > 0 ? (
        <section>
          <h2>{t.features.anchors}</h2>
          <ul>
            {anchorList.map((a) => (
              <li key={a}>
                <code>{a}</code>
              </li>
            ))}
          </ul>
        </section>
      ) : null}
      <Problems items={report.problems ?? []} title={t.features.problems} />
    </article>
  );
}
