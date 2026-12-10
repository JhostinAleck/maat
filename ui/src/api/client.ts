import type { FeatureMapReport } from "../generated/feature-map";
import type { GateReport } from "../generated/gate-report";
import type { Overview } from "../generated/machine-overview";
import type { PolicyChange } from "../generated/policy-edit-request";
import type { PolicyEditResult } from "../generated/policy-edit-result";
import type { PolicyView } from "../generated/policy-view";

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

function sessionToken(): string | undefined {
  return document.querySelector<HTMLMetaElement>('meta[name="maat-token"]')?.content;
}

async function postJson<T>(path: string, body: unknown): Promise<T> {
  const token = sessionToken();
  const res = await fetch(path, {
    method: "POST",
    headers: {
      Accept: "application/json",
      "Content-Type": "application/json",
      ...(token === undefined ? {} : { "X-Maat-Token": token }),
    },
    body: JSON.stringify(body),
  });
  if (!res.ok) {
    const failure = (await res.json().catch(() => ({}))) as { error?: string };
    throw new ApiError(res.status, failure.error ?? `HTTP ${String(res.status)}`);
  }
  return (await res.json()) as T;
}

export const api = {
  policy: (signal: AbortSignal) => getJson<PolicyView>("/api/policy", signal),
  previewPolicy: (changes: PolicyChange[]) =>
    postJson<PolicyEditResult>("/api/policy/preview", { changes }),
  applyPolicy: (changes: PolicyChange[]) =>
    postJson<PolicyEditResult>("/api/policy/apply", { changes }),
  featureMap: (signal: AbortSignal) => getJson<FeatureMapReport>("/api/feature-map", signal),
  gates: (signal: AbortSignal) => getJson<string[]>("/api/gates", signal),
  machine: (path: string, signal: AbortSignal) =>
    getJson<Overview>(`/api/machine?path=${encodeURIComponent(path)}`, signal),
  gate: (id: string, signal: AbortSignal) =>
    getJson<GateReport>(`/api/gates/${encodeURIComponent(id)}`, signal),
};
