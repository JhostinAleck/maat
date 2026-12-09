import type { FeatureMapReport } from "../generated/feature-map";
import { useMessages } from "../i18n/context";
import { href } from "../routing/route";
import { featureTone } from "./tone";

export function FeatureMapView({ report }: { report: FeatureMapReport }) {
  const t = useMessages();
  return (
    <section aria-labelledby="features-title">
      <h1 id="features-title">{t.features.title}</h1>
      {report.features.length === 0 ? (
        <p>{t.features.empty}</p>
      ) : (
        <table>
          <thead>
            <tr>
              <th scope="col">{t.features.columns.status}</th>
              <th scope="col">{t.features.columns.feature}</th>
              <th scope="col">{t.features.columns.owner}</th>
              <th scope="col">{t.features.columns.risk}</th>
            </tr>
          </thead>
          <tbody>
            {report.features.map(({ feature, status }) => (
              <tr key={feature.id} data-status={status}>
                <td>
                  <span className="badge" data-tone={featureTone[status]}>
                    {t.featureStatus[status]}
                  </span>
                </td>
                <td>
                  <a href={href({ kind: "feature", id: feature.id })}>{feature.title}</a>
                  <div className="muted">
                    <code>{feature.id}</code>
                  </div>
                </td>
                <td>{feature.owner ?? "—"}</td>
                <td>{feature.risk ? t.risk[feature.risk] : "—"}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </section>
  );
}
