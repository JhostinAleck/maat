import { render, screen, within } from "@testing-library/react";
import type { Overview } from "../generated/machine-overview";
import { LocaleProvider } from "../i18n/context";
import { MachineDiagram } from "./MachineDiagram";

const overview: Overview = {
  report: {
    machine: "order",
    initial: "cart",
    states: ["cart", "paid", "shipped"],
    finals: ["shipped"],
    edges: [
      { from: "cart", event: "PAY", to: "paid" },
      { from: "paid", event: "SHIP", to: "shipped", guard: "inStock" },
    ],
    findings: [],
  },
  test_paths: [
    {
      covers: { from: "cart", event: "PAY", to: "paid" },
      steps: [{ from: "cart", event: "PAY", to: "paid" }],
    },
  ],
};

test.each([
  ["en", "State machine machines/order.json", "1 test path", "not covered"],
  ["es", "Máquina de estado machines/order.json", "1 camino de prueba", "sin cubrir"],
] as const)(
  "renders the diagram and transition table in %s",
  (locale, title, covered, uncovered) => {
    render(
      <LocaleProvider locale={locale}>
        <MachineDiagram path="machines/order.json" overview={overview} />
      </LocaleProvider>,
    );
    expect(screen.getByRole("heading", { name: title })).toBeInTheDocument();
    expect(screen.getByRole("img")).toBeInTheDocument();
    const [, pay, ship] = screen.getAllByRole("row");
    if (!pay || !ship) throw new Error("expected two transitions");
    expect(within(pay).getByText(covered)).toBeInTheDocument();
    expect(within(ship).getByText(uncovered)).toBeInTheDocument();
    expect(within(ship).getByText("[inStock]")).toBeInTheDocument();
  },
);
