import type { Requirement, RequirementResult, Verdict } from "../generated/decision";

export interface Messages {
  loading: string;
  loadFailed: (reason: string) => string;
  gate: string;
  verdict: Record<Verdict, string>;
  status: Record<RequirementResult["status"], string>;
  requirement: Record<Requirement, string>;
  columns: { rule: string; level: string; status: string };
  commit: (sha: string) => string;
  workingTree: (digest: string) => string;
}

const en: Messages = {
  loading: "Loading…",
  loadFailed: (reason) => `Could not load the decision: ${reason}`,
  gate: "Gate",
  verdict: {
    allow: "Allowed",
    block: "Blocked",
    require_approval: "Approval required",
    require_verification: "Verification required",
  },
  status: {
    satisfied: "Satisfied",
    violated: "Violated",
    untrusted: "Non-deterministic evidence",
    inconclusive: "Inconclusive",
    missing: "No evidence",
  },
  requirement: { mandatory: "Mandatory", recommended: "Recommended" },
  columns: { rule: "Rule", level: "Level", status: "Status" },
  commit: (sha) => `commit ${sha}`,
  workingTree: (digest) => `working tree ${digest}`,
};

const es: Messages = {
  loading: "Cargando…",
  loadFailed: (reason) => `No se pudo cargar la decisión: ${reason}`,
  gate: "Gate",
  verdict: {
    allow: "Permitido",
    block: "Bloqueado",
    require_approval: "Requiere aprobación",
    require_verification: "Falta verificación",
  },
  status: {
    satisfied: "Cumple",
    violated: "Incumple",
    untrusted: "Evidencia no determinista",
    inconclusive: "No concluyente",
    missing: "Sin evidencia",
  },
  requirement: { mandatory: "Obligatoria", recommended: "Recomendada" },
  columns: { rule: "Regla", level: "Nivel", status: "Estado" },
  commit: (sha) => `commit ${sha}`,
  workingTree: (digest) => `árbol de trabajo ${digest}`,
};

export const locales = { en, es } as const;

export type Locale = keyof typeof locales;

export const defaultLocale: Locale = "en";

export function detectLocale(preferred: readonly string[]): Locale {
  for (const tag of preferred) {
    const base = tag.toLowerCase().split("-")[0];
    if (base === "en" || base === "es") return base;
  }
  return defaultLocale;
}
