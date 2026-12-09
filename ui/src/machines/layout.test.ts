import type { Overview } from "../generated/machine-overview";
import { edgeKey, layout } from "./layout";

const overview: Overview = {
  report: {
    machine: "order",
    initial: "cart",
    states: ["cancelled", "cart", "delivered", "paid", "limbo"],
    finals: ["cancelled", "delivered"],
    edges: [
      { from: "cart", event: "PAY", to: "paid" },
      { from: "cart", event: "CANCEL", to: "cancelled" },
      { from: "paid", event: "SHIP", to: "delivered", guard: "inStock" },
    ],
    findings: [{ kind: "unreachable", state: "limbo", message: "unreachable" }],
  },
  test_paths: [
    {
      covers: { from: "cart", event: "PAY", to: "paid" },
      steps: [{ from: "cart", event: "PAY", to: "paid" }],
    },
    {
      covers: { from: "paid", event: "SHIP", to: "delivered", guard: "inStock" },
      steps: [
        { from: "cart", event: "PAY", to: "paid" },
        { from: "paid", event: "SHIP", to: "delivered", guard: "inStock" },
      ],
    },
  ],
};

test("states are placed in columns by distance from the initial state", () => {
  const { states } = layout(overview);
  const x = (id: string) => states.find((s) => s.id === id)?.x;
  expect(x("cart")).toBeLessThan(x("paid") ?? 0);
  expect(x("paid")).toBe(x("cancelled"));
  expect(x("delivered")).toBeGreaterThan(x("paid") ?? 0);
  expect(x("limbo")).toBeGreaterThan(x("delivered") ?? 0);
});

test("initial, final and problem states are flagged", () => {
  const { states } = layout(overview);
  const s = (id: string) => states.find((p) => p.id === id);
  expect(s("cart")?.initial).toBe(true);
  expect(s("delivered")?.final).toBe(true);
  expect(s("cart")?.final).toBe(false);
  expect(s("limbo")?.final).toBe(false);
  expect(s("limbo")?.problem).toBe(true);
});

test("coverage counts how many test paths exercise each transition", () => {
  const { edges } = layout(overview);
  const coverage = Object.fromEntries(edges.map((e) => [edgeKey(e.edge), e.coverage]));
  expect(coverage["cart|PAY|paid|"]).toBe(2);
  expect(coverage["paid|SHIP|delivered|inStock"]).toBe(1);
  expect(coverage["cart|CANCEL|cancelled|"]).toBe(0);
});

test("the layout is deterministic", () => {
  expect(layout(overview)).toEqual(layout(overview));
});

test("long configuration names widen their column", () => {
  const long = "editor.form.editing | editor.upload.idle";
  const wide = layout({
    report: {
      machine: "doc",
      initial: long,
      states: [long, "x"],
      edges: [{ from: long, event: "GO", to: "x" }],
      findings: [],
    },
    test_paths: [],
  });
  const start = wide.states.find((s) => s.id === long);
  const next = wide.states.find((s) => s.id === "x");
  expect(start?.width ?? 0).toBeGreaterThan(long.length * 7);
  expect(next?.x ?? 0).toBeGreaterThan((start?.x ?? 0) + (start?.width ?? 0));
});
