import { useState, type SubmitEvent } from "react";
import type { PolicyChange } from "../generated/policy-edit-request";
import type { PolicyEditResult } from "../generated/policy-edit-result";
import type { PolicyView as Policy, Requirement } from "../generated/policy-view";
import { useMessages } from "../i18n/context";

export interface PolicyActions {
  preview: (changes: PolicyChange[]) => Promise<PolicyEditResult>;
  apply: (changes: PolicyChange[]) => Promise<PolicyEditResult>;
  applied: () => void;
}

function requirementOf(policy: Policy, changes: PolicyChange[], rule: string): Requirement {
  const latest = changes.filter((c) => c.op === "set_requirement" && c.rule === rule).at(-1);
  if (latest?.op === "set_requirement") return latest.requirement;
  return policy.rules.find((r) => r.id === rule)?.requirement ?? "recommended";
}

export function PolicyView({ policy, actions }: { policy: Policy; actions: PolicyActions }) {
  const t = useMessages();
  const [changes, setChanges] = useState<PolicyChange[]>([]);
  const [result, setResult] = useState<PolicyEditResult | undefined>();
  const [failure, setFailure] = useState<string | undefined>();
  const [saved, setSaved] = useState(false);
  const editable = policy.editable;

  const change = (next: PolicyChange[]) => {
    setChanges(next);
    setResult(undefined);
    setSaved(false);
  };
  const run = (action: (c: PolicyChange[]) => Promise<PolicyEditResult>, after?: () => void) => {
    setFailure(undefined);
    action(changes)
      .then((r) => {
        setResult(r);
        if (r.applied) {
          setChanges([]);
          setSaved(true);
          after?.();
        }
      })
      .catch((e: unknown) => {
        setFailure(e instanceof Error ? e.message : String(e));
      });
  };
  const addException = (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    const data = new FormData(event.currentTarget);
    const text = (name: string) => {
      const value = data.get(name);
      return typeof value === "string" ? value.trim() : "";
    };
    change([
      ...changes,
      {
        op: "add_exception",
        rule: text("rule"),
        paths: text("paths")
          .split(",")
          .map((p) => p.trim())
          .filter((p) => p.length > 0),
        reason: text("reason"),
        expires: text("expires"),
      },
    ]);
    event.currentTarget.reset();
  };

  return (
    <section aria-labelledby="policy-title">
      <h1 id="policy-title">
        {t.policy.title} <code>{policy.file}</code>
      </h1>
      {!editable && <p>{t.policy.readOnly}</p>}
      <table>
        <thead>
          <tr>
            <th>{t.policy.columns.rule}</th>
            <th>{t.policy.columns.plugin}</th>
            <th>{t.policy.columns.level}</th>
            <th>{t.policy.columns.origin}</th>
            <th>{t.policy.columns.exceptions}</th>
          </tr>
        </thead>
        <tbody>
          {policy.rules.map((rule) => (
            <tr key={rule.id}>
              <td>
                <code>{rule.id}</code>
                {rule.locked && (
                  <span className="badge" data-tone="warn">
                    {t.policy.locked}
                  </span>
                )}
              </td>
              <td>{rule.plugin}</td>
              <td>
                {editable && !rule.locked ? (
                  <select
                    aria-label={`${t.policy.columns.level} ${rule.id}`}
                    value={requirementOf(policy, changes, rule.id)}
                    onChange={(e) => {
                      change([
                        ...changes,
                        {
                          op: "set_requirement",
                          rule: rule.id,
                          requirement: e.target.value as Requirement,
                        },
                      ]);
                    }}
                  >
                    <option value="mandatory">{t.requirement.mandatory}</option>
                    <option value="recommended">{t.requirement.recommended}</option>
                  </select>
                ) : (
                  t.requirement[rule.requirement]
                )}
              </td>
              <td>{rule.defined_by}</td>
              <td>
                <ul>
                  {rule.exceptions.map((e) => (
                    <li key={`${e.source}:${e.paths.join(",")}:${e.expires}`}>
                      <code>{e.paths.join(", ")}</code> {e.reason}{" "}
                      {e.expired ? t.policy.expired : t.policy.until(e.expires)}
                    </li>
                  ))}
                </ul>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {editable && (
        <>
          <form onSubmit={addException} aria-label={t.policy.addException}>
            <h2>{t.policy.addException}</h2>
            <label>
              {t.policy.exceptionRule}
              <select name="rule" required>
                {policy.rules
                  .filter((r) => !r.locked)
                  .map((r) => (
                    <option key={r.id} value={r.id}>
                      {r.id}
                    </option>
                  ))}
              </select>
            </label>
            <label>
              {t.policy.exceptionPaths}
              <input name="paths" required />
            </label>
            <label>
              {t.policy.exceptionReason}
              <input name="reason" required />
            </label>
            <label>
              {t.policy.exceptionExpires}
              <input name="expires" type="date" required />
            </label>
            <button type="submit">{t.policy.add}</button>
          </form>
          <p role="status">{t.policy.pending(changes.length)}</p>
          <button
            type="button"
            disabled={changes.length === 0}
            onClick={() => {
              run(actions.preview);
            }}
          >
            {t.policy.preview}
          </button>
          <button
            type="button"
            disabled={result?.valid !== true || result.applied}
            onClick={() => {
              run(actions.apply, actions.applied);
            }}
          >
            {t.policy.apply}
          </button>
          <button
            type="button"
            disabled={changes.length === 0}
            onClick={() => {
              change([]);
            }}
          >
            {t.policy.discard}
          </button>
        </>
      )}
      {failure !== undefined && <p role="alert">{failure}</p>}
      {result !== undefined && !result.valid && (
        <div role="alert">
          <p>{t.policy.invalid}</p>
          <ul>
            {result.errors.map((e) => (
              <li key={e}>{e}</li>
            ))}
          </ul>
        </div>
      )}
      {result?.valid === true && !result.applied && (
        <div aria-live="polite">
          {result.descriptions.length > 0 ? (
            <>
              <p>{t.policy.weakens}</p>
              <ul>
                {result.descriptions.map((d) => (
                  <li key={d}>{d}</li>
                ))}
              </ul>
            </>
          ) : (
            <p>{t.policy.safe}</p>
          )}
        </div>
      )}
      {saved && <p aria-live="polite">{t.policy.applied}</p>}
    </section>
  );
}
