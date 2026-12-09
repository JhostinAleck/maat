import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

const home = process.env.MAAT_GESSO_HOME ?? join(homedir(), "Library", "Application Support", "maat", "gesso");
const project = process.env.MAAT_GESSO_PROJECT ?? "homelab";
const statePath = join(home, "missions.json");

function load() {
  try {
    return JSON.parse(readFileSync(statePath, "utf8"));
  } catch {
    return {};
  }
}

function gesso(args, mission) {
  const env = { ...process.env };
  delete env.GESSO_SESSION;
  if (mission) env.GESSO_MISSION = mission;
  else delete env.GESSO_MISSION;
  return execFileSync("gesso", args, { cwd: home, env, encoding: "utf8" });
}

function describe(task) {
  const f = task.finding;
  const lines = [
    `MAAT encontró un fallo en la rutina \`${f.routine}\`: la regla \`${f.rule}\` no se cumple.`,
    "",
    `**Resumen:** ${f.summary}`,
    "",
    `- Huella: \`${f.fingerprint}\``,
    `- Visto ${f.occurrences} vez/veces; primera vez: ${new Date(f.first_seen_ms).toISOString()}`,
  ];
  if (f.reproduce) lines.push(`- Reproducir: \`${f.reproduce.command.join(" ")}\``);
  lines.push(`- Rama sugerida: \`${task.branch}\``, `- Verificación: \`${task.verify.join(" ")}\``, "", "## Instrucciones", ...task.instructions.map((i) => `- ${i}`));
  const details = (f.diagnostics ?? []).slice(0, 5).map((d) => `- ${d.location?.path ? `\`${d.location.path}\`: ` : ""}${d.message}`);
  if (details.length > 0) lines.push("", "## Diagnósticos", ...details);
  lines.push("", "## Criterios de aceptación", `- \`${task.verify.join(" ")}\` permite el cambio.`, "- La siguiente ejecución de la rutina ya no reproduce el hallazgo (MAAT lo cierra solo).");
  return lines.join("\n");
}

const task = JSON.parse(readFileSync(0, "utf8"));
const escalated = task.action.action === "escalate";
const resolved = task.action.action === "resolved";
const fingerprint = task.finding.fingerprint;
mkdirSync(home, { recursive: true });
const state = load();
const existing = state[fingerprint];

if (resolved) {
  if (existing) gesso(["log", `MAAT ya no reproduce el hallazgo ${fingerprint}: resuelto. Puedes cerrar esta misión.`], existing);
} else if (!existing) {
  const title = `MAAT: ${task.finding.rule} falla (${fingerprint})`;
  const labels = escalated ? "maat,hallazgo,escalado" : "maat,hallazgo";
  const out = gesso(["nueva", title, project, "--desc", describe(task), "--prioridad", escalated ? "3" : "2", "--etiquetas", labels]);
  const code = out.match(/M-\d+/)?.[0];
  if (!code) throw new Error(`gesso did not return a mission code: ${out}`);
  state[fingerprint] = code;
  writeFileSync(statePath, JSON.stringify(state, null, 2) + "\n");
  if (escalated) gesso(["log", `Escalado a una persona: ${task.action.reason}`], code);
} else if (escalated) {
  gesso(["log", `Escalado a una persona: ${task.action.reason}`], existing);
} else {
  const attempts = (task.finding.attempts ?? []).length + 1;
  gesso(["log", `MAAT: el hallazgo ${fingerprint} sigue reproduciéndose (intento ${attempts}). ${task.finding.summary}`], existing);
}
