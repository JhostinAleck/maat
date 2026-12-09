import { render, screen, within } from "@testing-library/react";
import type { Decision } from "../generated/decision";
import { LocaleProvider } from "../i18n/context";
import type { Locale } from "../i18n/messages";
import { GateDecision } from "./GateDecision";

const decision: Decision = {
  gate: "merge",
  subject: { kind: "git_commit", sha: "ab".repeat(20) },
  verdict: "block",
  results: [
    {
      rule: "architecture.layers",
      requirement: "mandatory",
      accept_non_deterministic: false,
      status: "violated",
      evidence: ["sha256:01"],
    },
    {
      rule: "style.naming",
      requirement: "recommended",
      accept_non_deterministic: true,
      status: "missing",
    },
  ],
};

test.each([
  ["en", "Blocked", "Violated", "No evidence"],
  ["es", "Bloqueado", "Incumple", "Sin evidencia"],
] as const)(
  "renders the verdict and every requirement in %s",
  (locale: Locale, verdict, violated, missing) => {
    render(
      <LocaleProvider locale={locale}>
        <GateDecision decision={decision} />
      </LocaleProvider>,
    );
    expect(screen.getByRole("status")).toHaveTextContent(verdict);
    const [, layers, naming, ...rest] = screen.getAllByRole("row");
    expect(rest).toHaveLength(0);
    if (!layers || !naming) throw new Error("expected two requirement rows");
    expect(within(layers).getByText(violated)).toBeInTheDocument();
    expect(within(naming).getByText(missing)).toBeInTheDocument();
  },
);
