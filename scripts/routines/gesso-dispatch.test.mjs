import { execFileSync } from "node:child_process";
import assert from "node:assert/strict";
import { chmodSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

const script = new URL("./gesso-dispatch.mjs", import.meta.url).pathname;

function setup() {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), "maat-gesso-")));
  const bin = join(dir, "bin");
  execFileSync("mkdir", ["-p", bin]);
  const fake = join(bin, "gesso");
  writeFileSync(
    fake,
    `#!/usr/bin/env node
const fs = require("node:fs");
fs.appendFileSync(${JSON.stringify(join(dir, "calls.jsonl"))}, JSON.stringify({ args: process.argv.slice(2), cwd: process.cwd(), mission: process.env.GESSO_MISSION ?? null, session: process.env.GESSO_SESSION ?? null }) + "\\n");
if (process.argv[2] === "nueva") console.log("✓ M-777 creada");
`,
  );
  chmodSync(fake, 0o755);
  return { dir, env: { ...process.env, PATH: `${bin}:${process.env.PATH}`, MAAT_GESSO_HOME: join(dir, "home"), GESSO_SESSION: "agent-session", GESSO_MISSION: "M-001" } };
}

const task = (action, attempts = 0) => ({
  schema_version: 1,
  action,
  branch: "maat/fix-abc",
  verify: ["maat", "gate", "evaluate", "merge", "--fresh"],
  instructions: ["Fix the code, not the policy"],
  finding: { fingerprint: action.fingerprint, routine: "nightly", rule: "fuzz.properties", summary: "x = 3 breaks it", occurrences: 1, first_seen_ms: 0, attempts: Array(attempts).fill({}), diagnostics: [{ message: "x = 3 breaks it" }] },
});

function run(env, payload) {
  execFileSync("node", [script], { env, input: JSON.stringify(payload) });
}

function calls(dir) {
  return readFileSync(join(dir, "calls.jsonl"), "utf8").trim().split("\n").map((l) => JSON.parse(l));
}

test("one mission per finding, later attempts log to it, escalation is recorded", { skip: process.platform === "win32" }, () => {
  const { dir, env } = setup();
  run(env, task({ action: "dispatch", fingerprint: "abc" }));
  run(env, task({ action: "dispatch", fingerprint: "abc" }, 1));
  run(env, task({ action: "escalate", fingerprint: "abc", reason: "still failing after 2 remediation attempts" }, 2));
  run(env, task({ action: "resolved", fingerprint: "abc" }, 2));
  run(env, task({ action: "resolved", fingerprint: "never-dispatched" }, 0));
  const [create, again, escalate, resolved, ...rest] = calls(dir);
  assert.deepEqual([resolved.args[0], resolved.mission], ["log", "M-777"]);
  assert.match(resolved.args[1], /resuelto/);
  assert.equal(rest.length, 0, "no mission is created for a finding that was never dispatched");
  assert.equal(create.args[0], "nueva");
  assert.equal(create.args[2], "homelab");
  assert.match(create.args[1], /fuzz\.properties falla \(abc\)/);
  assert.equal(create.mission, null);
  assert.deepEqual([again.args[0], again.mission], ["log", "M-777"]);
  assert.match(again.args[1], /intento 2/);
  assert.deepEqual([escalate.args[0], escalate.mission], ["log", "M-777"]);
  assert.match(escalate.args[1], /Escalado a una persona/);
  for (const c of calls(dir)) {
    assert.equal(c.session, null, "never act on behalf of a live agent session");
    assert.equal(c.cwd, join(dir, "home"), "never run from a directory an agent session could match");
  }
  rmSync(dir, { recursive: true, force: true });
});
