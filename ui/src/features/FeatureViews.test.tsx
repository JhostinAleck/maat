import { render, screen, within } from "@testing-library/react";
import type { FeatureMapReport } from "../generated/feature-map";
import { LocaleProvider } from "../i18n/context";
import type { Locale } from "../i18n/messages";
import { FeatureMapView } from "./FeatureMapView";
import { FeatureView } from "./FeatureView";

const report: FeatureMapReport = {
  subject: { kind: "git_commit", sha: "ab".repeat(20) },
  features: [
    {
      path: ".maat/features/orders.place.toml",
      status: "failing",
      feature: {
        version: 1,
        id: "orders.place",
        title: "Place an order",
        owner: "team-orders",
        risk: "high",
        depends_on: ["cart.view"],
      },
      rules: [
        {
          rule: "architecture.layers",
          defined: true,
          outcome: "failed",
          evidence: "sha256:01",
          diagnostics: [
            {
              severity: "error",
              message: "layer `domain` must not depend on layer `infrastructure`",
              location: { path: "src/domain/order.ts", start: { line: 1, column: 27 } },
              help: "Depend on an abstraction in an allowed layer.",
            },
          ],
        },
        { rule: "tests.unit", defined: false },
      ],
      problems: [{ severity: "error", message: "anchor files `x` matches no file" }],
    },
  ],
};

function inLocale(locale: Locale, ui: React.ReactNode) {
  return render(<LocaleProvider locale={locale}>{ui}</LocaleProvider>);
}

test.each([
  ["en", "Failing", "High"],
  ["es", "Falla", "Alto"],
] as const)("feature map in %s links to each feature", (locale, status, risk) => {
  inLocale(locale, <FeatureMapView report={report} />);
  const [, row] = screen.getAllByRole("row");
  if (!row) throw new Error("expected a feature row");
  expect(within(row).getByText(status)).toBeInTheDocument();
  expect(within(row).getByText(risk)).toBeInTheDocument();
  expect(within(row).getByRole("link", { name: "Place an order" })).toHaveAttribute(
    "href",
    "#/features/orders.place",
  );
});

test("feature view shows rules, dependencies and problems", () => {
  const feature = report.features[0];
  if (!feature) throw new Error("fixture must have a feature");
  inLocale("en", <FeatureView report={feature} />);
  expect(screen.getByRole("status")).toHaveTextContent("Failing");
  expect(screen.getByText(/architecture\.layers/).parentElement).toHaveTextContent("Failed");
  expect(screen.getByText(/tests\.unit/).parentElement).toHaveTextContent(
    "Not defined by the policy",
  );
  expect(screen.getByRole("link", { name: "cart.view" })).toHaveAttribute(
    "href",
    "#/features/cart.view",
  );
  expect(screen.getByText("anchor files `x` matches no file")).toBeInTheDocument();
  expect(screen.getByText("src/domain/order.ts:1:27")).toBeInTheDocument();
  expect(screen.getByText("Depend on an abstraction in an allowed layer.")).toBeInTheDocument();
});

test("empty map says so", () => {
  inLocale("es", <FeatureMapView report={{ ...report, features: [] }} />);
  expect(screen.getByText("No hay features declaradas en .maat/features.")).toBeInTheDocument();
});
