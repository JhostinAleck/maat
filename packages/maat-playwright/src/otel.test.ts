import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { JsonTraceSerializer } from "@opentelemetry/otlp-transformer";
import {
  InMemorySpanExporter,
  SimpleSpanProcessor,
  TracerProvider,
} from "@opentelemetry/sdk-trace";
import { createActor, createMachine } from "xstate";
import { maatInspector, spanSink } from "./trace";

const maat = process.env.MAAT_BIN;
const order = readFileSync(fileURLToPath(new URL("../e2e/order.json", import.meta.url)), "utf8");

function exportedRun(
  events: string[],
  extra?: (span: { addEvent: (n: string, a: Record<string, string>) => unknown }) => void,
): Uint8Array {
  const exporter = new InMemorySpanExporter();
  const provider = new TracerProvider({ spanProcessors: [new SimpleSpanProcessor({ exporter })] });
  const span = provider.getTracer("shop").startSpan("checkout");
  const actor = createActor(createMachine(JSON.parse(order) as never), {
    inspect: maatInspector(spanSink(() => span)),
  }).start();
  for (const type of events) actor.send({ type });
  extra?.(span);
  span.end();
  const bytes = JsonTraceSerializer.serializeRequest(exporter.getFinishedSpans());
  if (bytes === undefined) throw new Error("no OTLP payload");
  return bytes;
}

function conformance(payload: Uint8Array): {
  outcome: string;
  assurance: string;
  diagnostics: { message: string }[];
} {
  const root = mkdtempSync(join(tmpdir(), "maat-otel-"));
  mkdirSync(join(root, "machines"));
  mkdirSync(join(root, "telemetry"));
  writeFileSync(join(root, "machines/order.json"), order);
  writeFileSync(join(root, "telemetry/export.json"), payload);
  const request = {
    protocol: 1,
    rule: "conformance.production",
    config: { machine: "machines/order.json", otlp: ["telemetry"] },
    root,
    exclude: [],
  };
  const output = execFileSync(maat ?? "", ["plugin", "exec", "conformance"], {
    input: JSON.stringify(request),
    encoding: "utf8",
  });
  rmSync(root, { recursive: true, force: true });
  return JSON.parse(output) as never;
}

test("spanSink records transitions as span events", () => {
  const added: [string, Record<string, string> | undefined][] = [];
  const sink = spanSink(() => ({ addEvent: (name, attributes) => added.push([name, attributes]) }));
  sink({
    machine: "order",
    from: "cart",
    event: "CHECKOUT",
    to: "payment.pending",
    session: "x:1",
  });
  sink({ machine: "order", from: "a", event: "E", to: "b" });
  expect(added).toEqual([
    [
      "maat.transition",
      {
        "maat.machine": "order",
        "maat.from": "cart",
        "maat.event": "CHECKOUT",
        "maat.to": "payment.pending",
        "maat.session": "x:1",
      },
    ],
    [
      "maat.transition",
      { "maat.machine": "order", "maat.from": "a", "maat.event": "E", "maat.to": "b" },
    ],
  ]);
  expect(() => {
    spanSink(() => undefined)({ machine: "m", from: "a", event: "E", to: "b" });
  }).not.toThrow();
});

test.skipIf(!maat)("OTLP exported by the OpenTelemetry SDK is checked against the model", () => {
  const conforming = conformance(exportedRun(["CHECKOUT", "PAY", "SHIP", "DELIVER"]));
  expect(conforming.outcome, JSON.stringify(conforming.diagnostics)).toBe("passed");
  expect(conforming.assurance).toBe("runtime_observed");

  const diverging = conformance(
    exportedRun(["CHECKOUT"], (span) =>
      span.addEvent("maat.transition", {
        "maat.machine": "order",
        "maat.from": "payment.pending",
        "maat.event": "SHIP",
        "maat.to": "shipped",
      }),
    ),
  );
  expect(diverging.outcome).toBe("failed");
  expect(diverging.diagnostics.map((d) => d.message).join("\n")).toContain("on `SHIP`");
});
