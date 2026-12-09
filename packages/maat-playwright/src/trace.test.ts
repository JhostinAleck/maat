import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { createActor, createMachine, fromPromise, waitFor } from "xstate";
import { configuration, maatInspector, type TraceStep } from "./trace";

const fixture = (name: string): unknown =>
  JSON.parse(readFileSync(fileURLToPath(new URL(`../e2e/${name}`, import.meta.url)), "utf8"));

test("configuration names match MAAT's", () => {
  expect(configuration("cart")).toBe("cart");
  expect(configuration({ payment: "pending" })).toBe("payment.pending");
  expect(configuration({ editor: { upload: "idle", form: "valid" } })).toBe(
    "editor.form.valid | editor.upload.idle",
  );
});

test("the inspector records transitions with real XState event names", async () => {
  const steps: TraceStep[] = [];
  const machine = createMachine(
    {
      id: "pay",
      initial: "idle",
      states: {
        idle: { on: { GO: "charging" } },
        charging: { invoke: { id: "charge", src: "charge", onDone: "paid", onError: "idle" } },
        paid: { type: "final" },
      },
    },
    { actors: { charge: fromPromise(() => Promise.resolve("ok")) } },
  );
  const actor = createActor(machine, { inspect: maatInspector((s) => steps.push(s)) }).start();
  actor.send({ type: "GO" });
  await waitFor(actor, (s) => s.status === "done");
  expect(steps).toEqual([
    { machine: "pay", from: "idle", event: "GO", to: "charging" },
    { machine: "pay", from: "charging", event: "xstate.done.actor.charge", to: "paid" },
  ]);
});

test("by default the inspector records into the window trace", () => {
  globalThis.__MAAT_TRACE__ = [];
  const actor = createActor(createMachine(fixture("order.json") as never), {
    inspect: maatInspector(),
  }).start();
  actor.send({ type: "CHECKOUT" });
  expect(globalThis.__MAAT_TRACE__).toEqual([
    { machine: "order", from: "cart", event: "CHECKOUT", to: "payment.pending" },
  ]);
});

interface Edge {
  from: string;
  event: string;
  to: string;
}

function permitted(edges: Edge[], step: TraceStep): boolean {
  const matches = (edge: Edge) => edge.event === step.event;
  const automatic = (edge: Edge) => edge.event === "always" || edge.event === "done";
  const frontier = edges.filter((e) => e.from === step.from && matches(e)).map((e) => e.to);
  const seen = new Set(frontier);
  for (let state = frontier.shift(); state !== undefined; state = frontier.shift()) {
    if (state === step.to) return true;
    for (const e of edges)
      if (e.from === state && automatic(e) && !seen.has(e.to)) {
        seen.add(e.to);
        frontier.push(e.to);
      }
  }
  return false;
}

const maat = process.env.MAAT_BIN;

test.skipIf(!maat)("XState never takes a transition MAAT's model does not allow", () => {
  for (const name of ["document.json", "order.json"]) {
    const file = fileURLToPath(new URL(`../e2e/${name}`, import.meta.url));
    const report = JSON.parse(
      execFileSync(maat ?? "", ["machine", "inspect", file, "--format", "json"], {
        encoding: "utf8",
      }),
    ) as {
      edges: Edge[];
    };
    const events = [...new Set(report.edges.map((e) => e.event))].filter(
      (e) => e !== "always" && e !== "done",
    );
    let seed = 7;
    const random = () => {
      seed = (seed * 48271) % 2147483647;
      return seed / 2147483647;
    };
    for (let run = 0; run < 200; run++) {
      const steps: TraceStep[] = [];
      const machine = createMachine(fixture(name) as never, {
        guards: { isValid: () => random() < 0.5, uploadDone: () => random() < 0.5 },
      });
      const actor = createActor(machine, { inspect: maatInspector((s) => steps.push(s)) }).start();
      for (let i = 0; i < 12; i++) {
        const event = events[Math.floor(random() * events.length)];
        if (event !== undefined) actor.send({ type: event });
      }
      for (const step of steps)
        expect(permitted(report.edges, step), `${name}: ${JSON.stringify(step)}`).toBe(true);
    }
  }
});
