import type { InspectionEvent } from "xstate";

export interface TraceStep {
  machine: string;
  from: string;
  event: string;
  to: string;
  session?: string;
}

declare global {
  var __MAAT_TRACE__: TraceStep[] | undefined;
}

export const SEPARATOR = " | ";

function leaves(value: unknown, prefix: string[], out: string[]): void {
  if (typeof value === "string") {
    out.push([...prefix, value].join("."));
    return;
  }
  if (value !== null && typeof value === "object") {
    for (const [key, child] of Object.entries(value)) leaves(child, [...prefix, key], out);
  }
}

export function configuration(value: unknown): string {
  const out: string[] = [];
  leaves(value, [], out);
  return out.sort().join(SEPARATOR);
}

export function recordToWindow(step: TraceStep): void {
  (globalThis.__MAAT_TRACE__ ??= []).push(step);
}

interface MachineSnapshotLike {
  value?: unknown;
  machine?: { id?: string };
}

export function maatInspector(sink: (step: TraceStep) => void = recordToWindow) {
  const previous = new Map<string, { snapshot: unknown; configuration: string }>();
  return (event: InspectionEvent): void => {
    if (event.type !== "@xstate.snapshot") return;
    const snapshot = event.snapshot as MachineSnapshotLike;
    const machine = snapshot.machine?.id;
    if (machine === undefined || snapshot.value === undefined) return;
    const session = event.actorRef.sessionId;
    const to = configuration(snapshot.value);
    const before = previous.get(session);
    previous.set(session, { snapshot: event.snapshot, configuration: to });
    if (
      before === undefined ||
      event.event.type === "xstate.init" ||
      before.snapshot === event.snapshot
    )
      return;
    sink({ machine, from: before.configuration, event: event.event.type, to, session });
  };
}

export const TRANSITION_EVENT = "maat.transition";

export interface SpanLike {
  addEvent(name: string, attributes?: Record<string, string>): unknown;
}

export function spanSink(span: () => SpanLike | undefined) {
  return (step: TraceStep): void => {
    span()?.addEvent(TRANSITION_EVENT, {
      "maat.machine": step.machine,
      "maat.from": step.from,
      "maat.event": step.event,
      "maat.to": step.to,
      ...(step.session === undefined ? {} : { "maat.session": step.session }),
    });
  };
}
