import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { createActor, createMachine } from "xstate";
import { configuration } from "./trace";

const MACHINES = ["conflicts.json", "document.json", "order.json", "player.json", "semantics.json"];
const RUNS = 2500;
const STEPS = 16;
const golden = fileURLToPath(
  new URL("../../../crates/maat-machines/tests/fixtures/xstate-golden.json", import.meta.url),
);

interface Corpus {
  machines: Record<
    string,
    { initial: number; names: string[]; events: string[]; traces: number[][][] }
  >;
}

function generate(): Corpus {
  const corpus: Corpus = { machines: {} };
  for (const name of MACHINES) {
    const config = JSON.parse(
      readFileSync(fileURLToPath(new URL(`../e2e/${name}`, import.meta.url)), "utf8"),
    ) as { on?: Record<string, unknown>; states?: Record<string, unknown> };
    const events = [...new Set(JSON.stringify(config).match(/"[A-Z][A-Z_]*"(?=:)/g) ?? [])]
      .map((e) => e.slice(1, -1))
      .sort();
    const names: string[] = [];
    const index = (value: string) => {
      const found = names.indexOf(value);
      if (found >= 0) return found;
      names.push(value);
      return names.length - 1;
    };
    const eventNames: string[] = [];
    const eventIndex = (value: string) => {
      const found = eventNames.indexOf(value);
      if (found >= 0) return found;
      eventNames.push(value);
      return eventNames.length - 1;
    };
    const initial = index(
      configuration(createActor(createMachine(config as never)).getSnapshot().value),
    );
    const seen = new Set<string>();
    const traces: number[][][] = [];
    let seed = 11;
    const random = () => {
      seed = (seed * 48271) % 2147483647;
      return seed / 2147483647;
    };
    for (let run = 0; run < RUNS; run++) {
      const trace: number[][] = [];
      const machine = createMachine(config as never, {
        guards: {
          isValid: () => random() < 0.5,
          uploadDone: () => random() < 0.5,
          ready: () => random() < 0.5,
        },
      });
      const actor = createActor(machine).start();
      for (let i = 0; i < STEPS; i++) {
        const snapshot = actor.getSnapshot();
        if (snapshot.status !== "active") break;
        const enabled = events.filter((e) => snapshot.can({ type: e }));
        const pool = enabled.length > 0 && random() < 0.9 ? enabled : events;
        const event = pool[Math.floor(random() * pool.length)];
        if (event === undefined) continue;
        actor.send({ type: event });
        trace.push([eventIndex(event), index(configuration(actor.getSnapshot().value))]);
      }
      const key = JSON.stringify(trace);
      if (trace.length > 0 && !seen.has(key)) {
        seen.add(key);
        traces.push(trace);
      }
    }
    corpus.machines[name] = { initial, names, events: eventNames, traces };
  }
  return corpus;
}

test(
  "the XState golden corpus that MAAT's Rust tests replay is current",
  { timeout: 120_000 },
  () => {
    const text = `${JSON.stringify(generate())}\n`;
    if (process.env.MAAT_UPDATE_GOLDEN === "1" || !existsSync(golden)) writeFileSync(golden, text);
    expect(
      readFileSync(golden, "utf8") === text,
      "regenerate with MAAT_UPDATE_GOLDEN=1 pnpm test",
    ).toBe(true);
  },
);
