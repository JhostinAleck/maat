import type { Decision } from "../generated/decision";
import { useMessages } from "../i18n/context";
import type { Messages } from "../i18n/messages";

function subjectLabel(subject: Decision["subject"], t: Messages): string {
  switch (subject.kind) {
    case "git_commit":
      return t.commit(subject.sha.slice(0, 12));
    case "working_tree":
      return t.workingTree(subject.digest);
  }
}

export function GateDecision({ decision }: { decision: Decision }) {
  const t = useMessages();
  return (
    <section aria-labelledby="gate-title" data-verdict={decision.verdict}>
      <header>
        <h1 id="gate-title">
          {t.gate} <code>{decision.gate}</code>
        </h1>
        <p role="status">{t.verdict[decision.verdict]}</p>
        <p>{subjectLabel(decision.subject, t)}</p>
      </header>
      <table>
        <thead>
          <tr>
            <th scope="col">{t.columns.rule}</th>
            <th scope="col">{t.columns.level}</th>
            <th scope="col">{t.columns.status}</th>
          </tr>
        </thead>
        <tbody>
          {decision.results.map((result) => (
            <tr key={result.rule} data-status={result.status}>
              <td>
                <code>{result.rule}</code>
              </td>
              <td>{t.requirement[result.requirement]}</td>
              <td>{t.status[result.status]}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}
