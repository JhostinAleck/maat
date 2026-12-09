import type { FeatureMapReport } from "../generated/feature-map";
import type { GateReport } from "../generated/gate-report";
import type { Overview } from "../generated/machine-overview";

export class ApiError extends Error {
  constructor(
    readonly status: number,
    message: string,
  ) {
    super(message);
  }
}

async function getJson<T>(path: string, signal: AbortSignal): Promise<T> {
  const res = await fetch(path, { signal, headers: { Accept: "application/json" } });
  if (!res.ok) {
    const body = (await res.json().catch(() => ({}))) as { error?: string };
    throw new ApiError(res.status, body.error ?? `HTTP ${String(res.status)}`);
  }
  return (await res.json()) as T;
}

export const api = {
  featureMap: (signal: AbortSignal) => getJson<FeatureMapReport>("/api/feature-map", signal),
  gates: (signal: AbortSignal) => getJson<string[]>("/api/gates", signal),
  machine: (path: string, signal: AbortSignal) =>
    getJson<Overview>(`/api/machine?path=${encodeURIComponent(path)}`, signal),
  gate: (id: string, signal: AbortSignal) =>
    getJson<GateReport>(`/api/gates/${encodeURIComponent(id)}`, signal),
};
