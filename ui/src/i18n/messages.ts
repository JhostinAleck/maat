import type { Requirement, RequirementResult, Verdict } from "../generated/decision";
import type { FeatureStatus, Outcome, Risk } from "../generated/feature-map";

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
  nav: { features: string; gate: string; policy: string };
  policy: {
    title: string;
    readOnly: string;
    columns: { rule: string; plugin: string; level: string; origin: string; exceptions: string };
    locked: string;
    expired: string;
    until: (date: string) => string;
    addException: string;
    exceptionRule: string;
    exceptionPaths: string;
    exceptionReason: string;
    exceptionExpires: string;
    add: string;
    pending: (count: number) => string;
    preview: string;
    apply: string;
    discard: string;
    invalid: string;
    weakens: string;
    safe: string;
    applied: string;
  };
  features: {
    title: string;
    empty: string;
    columns: { status: string; feature: string; owner: string; risk: string };
    problems: string;
    rules: string;
    anchors: string;
    dependsOn: string;
    actors: string;
    noEvidence: string;
    undefinedRule: string;
    back: string;
    notFound: (id: string) => string;
  };
  featureStatus: Record<FeatureStatus, string>;
  risk: Record<Risk, string>;
  outcome: Record<Outcome, string>;
  pageNotFound: string;
  machines: {
    title: (path: string) => string;
    diagramLabel: (machine: string) => string;
    summary: (states: number, transitions: number, paths: number) => string;
    transitions: string;
    columns: { from: string; event: string; to: string; coverage: string };
    coverage: (paths: number) => string;
  };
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
  nav: { features: "Features", gate: "Merge gate", policy: "Policy" },
  policy: {
    title: "Policy",
    readOnly: "Read-only. Start the UI with `maat ui --edit` to change the repository policy.",
    columns: {
      rule: "Rule",
      plugin: "Plugin",
      level: "Level",
      origin: "Defined in",
      exceptions: "Exceptions",
    },
    locked: "locked",
    expired: "expired",
    until: (date) => `until ${date}`,
    addException: "Add an exception",
    exceptionRule: "Rule",
    exceptionPaths: "Paths (comma-separated globs)",
    exceptionReason: "Reason",
    exceptionExpires: "Expires",
    add: "Add",
    pending: (count) => (count === 1 ? "1 pending change" : `${String(count)} pending changes`),
    preview: "Preview",
    apply: "Apply to .maat/maat.toml",
    discard: "Discard",
    invalid: "These changes are not valid:",
    weakens: "These changes weaken the policy and will need approval in CI:",
    safe: "These changes do not weaken the policy.",
    applied: "Saved to .maat/maat.toml.",
  },
  features: {
    title: "Feature map",
    empty: "No features declared in .maat/features.",
    columns: { status: "Status", feature: "Feature", owner: "Owner", risk: "Risk" },
    problems: "Problems",
    rules: "Rules",
    anchors: "Anchors",
    dependsOn: "Depends on",
    actors: "Actors",
    noEvidence: "No evidence for this code",
    undefinedRule: "Not defined by the policy",
    back: "All features",
    notFound: (id) => `Unknown feature ${id}`,
  },
  featureStatus: {
    broken: "Broken",
    failing: "Failing",
    verified: "Verified",
    unverified: "Unverified",
  },
  risk: { low: "Low", medium: "Medium", high: "High", critical: "Critical" },
  outcome: {
    passed: "Passed",
    failed: "Failed",
    skipped: "Skipped",
    unknown: "Unknown",
    error: "Error",
    not_applicable: "Not applicable",
  },
  pageNotFound: "Page not found",
  machines: {
    title: (path) => `State machine ${path}`,
    diagramLabel: (machine) => `Diagram of state machine ${machine}`,
    summary: (states, transitions, paths) =>
      `${String(states)} states, ${String(transitions)} transitions, ${String(paths)} generated test paths`,
    transitions: "Transitions",
    columns: { from: "From", event: "Event", to: "To", coverage: "Test paths" },
    coverage: (paths) =>
      paths === 0 ? "not covered" : paths === 1 ? "1 test path" : `${String(paths)} test paths`,
  },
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
  nav: { features: "Features", gate: "Gate de merge", policy: "Política" },
  policy: {
    title: "Política",
    readOnly:
      "Solo lectura. Inicia la UI con `maat ui --edit` para cambiar la política del repositorio.",
    columns: {
      rule: "Regla",
      plugin: "Plugin",
      level: "Nivel",
      origin: "Definida en",
      exceptions: "Excepciones",
    },
    locked: "bloqueada",
    expired: "vencida",
    until: (date) => `hasta ${date}`,
    addException: "Agregar una excepción",
    exceptionRule: "Regla",
    exceptionPaths: "Rutas (globs separados por comas)",
    exceptionReason: "Motivo",
    exceptionExpires: "Vence",
    add: "Agregar",
    pending: (count) =>
      count === 1 ? "1 cambio pendiente" : `${String(count)} cambios pendientes`,
    preview: "Vista previa",
    apply: "Aplicar a .maat/maat.toml",
    discard: "Descartar",
    invalid: "Estos cambios no son válidos:",
    weakens: "Estos cambios debilitan la política y necesitarán aprobación en la CI:",
    safe: "Estos cambios no debilitan la política.",
    applied: "Guardado en .maat/maat.toml.",
  },
  features: {
    title: "Mapa de features",
    empty: "No hay features declaradas en .maat/features.",
    columns: { status: "Estado", feature: "Feature", owner: "Responsable", risk: "Riesgo" },
    problems: "Problemas",
    rules: "Reglas",
    anchors: "Anclas",
    dependsOn: "Depende de",
    actors: "Actores",
    noEvidence: "Sin evidencia para este código",
    undefinedRule: "No la define la política",
    back: "Todas las features",
    notFound: (id) => `Feature desconocida ${id}`,
  },
  featureStatus: {
    broken: "Rota",
    failing: "Falla",
    verified: "Verificada",
    unverified: "Sin verificar",
  },
  risk: { low: "Bajo", medium: "Medio", high: "Alto", critical: "Crítico" },
  outcome: {
    passed: "Pasó",
    failed: "Falló",
    skipped: "Omitida",
    unknown: "Desconocido",
    error: "Error",
    not_applicable: "No aplica",
  },
  pageNotFound: "Página no encontrada",
  machines: {
    title: (path) => `Máquina de estado ${path}`,
    diagramLabel: (machine) => `Diagrama de la máquina de estado ${machine}`,
    summary: (states, transitions, paths) =>
      `${String(states)} estados, ${String(transitions)} transiciones, ${String(paths)} caminos de prueba generados`,
    transitions: "Transiciones",
    columns: { from: "Desde", event: "Evento", to: "Hacia", coverage: "Caminos de prueba" },
    coverage: (paths) =>
      paths === 0
        ? "sin cubrir"
        : paths === 1
          ? "1 camino de prueba"
          : `${String(paths)} caminos de prueba`,
  },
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
