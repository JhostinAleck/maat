import { execFileSync, spawnSync } from "node:child_process";
import assert from "node:assert/strict";
import { chmodSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

const script = new URL("./audit-main.mjs", import.meta.url).pathname;

function audit(commits, runs) {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), "maat-audit-")));
  const bin = join(dir, "bin");
  execFileSync("mkdir", ["-p", bin]);
  const fake = join(bin, "gh");
  writeFileSync(
    fake,
    `#!/usr/bin/env node
const path = process.argv[3];
if (path.includes("/commits?")) console.log(${JSON.stringify(JSON.stringify(commits))});
else console.log(${JSON.stringify(JSON.stringify({ workflow_runs: runs }))});
`,
  );
  chmodSync(fake, 0o755);
  const result = spawnSync("node", [script], {
    env: { ...process.env, PATH: `${bin}:${process.env.PATH}`, MAAT_AUDIT_REPO: "o/r" },
    encoding: "utf8",
  });
  rmSync(dir, { recursive: true, force: true });
  return result;
}

const skip = { skip: process.platform === "win32" };

test("a gated head passes, including after cancelled runs", skip, () => {
  const out = audit([{ sha: "a".repeat(40) }], [
    { status: "completed", conclusion: "cancelled" },
    { status: "completed", conclusion: "success" },
  ]);
  assert.equal(out.status, 0, out.stderr);
});

test("a head without a run or with only failures is a finding", skip, () => {
  const missing = audit([{ sha: "b".repeat(40) }], []);
  assert.equal(missing.status, 1);
  assert.match(missing.stderr, /has no ci\.yml run/);
  const failed = audit([{ sha: "c".repeat(40) }], [{ status: "completed", conclusion: "failure" }]);
  assert.equal(failed.status, 1);
  assert.match(failed.stderr, /never passed ci\.yml/);
});

test("nothing old enough is nothing to audit", skip, () => {
  assert.equal(audit([], []).status, 0);
});
