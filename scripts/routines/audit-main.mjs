import { execFileSync } from "node:child_process";

const SETTLE_MS = Number(process.env.MAAT_AUDIT_SETTLE_MINUTES ?? 120) * 60_000;
const workflow = process.env.MAAT_AUDIT_WORKFLOW ?? "ci.yml";
const branch = process.env.MAAT_AUDIT_BRANCH ?? "main";

function gh(args) {
  return execFileSync("gh", args, { encoding: "utf8", env: { ...process.env, GH_PROMPT_DISABLED: "1" } });
}

function repository() {
  if (process.env.MAAT_AUDIT_REPO) return process.env.MAAT_AUDIT_REPO;
  const url = execFileSync("git", ["remote", "get-url", "origin"], { encoding: "utf8" }).trim();
  const match = url.match(/github\.com[:/](.+?)(\.git)?$/);
  if (!match) throw new Error(`origin is not a GitHub repository: ${url}`);
  return match[1];
}

const repo = repository();
const until = new Date(Date.now() - SETTLE_MS).toISOString();
const [head] = JSON.parse(gh(["api", `repos/${repo}/commits?sha=${branch}&until=${until}&per_page=1`]));
if (!head) {
  console.log(`no commit on ${branch} is older than the settle time; nothing to audit`);
  process.exit(0);
}
const runs = JSON.parse(gh(["api", `repos/${repo}/actions/workflows/${workflow}/runs?head_sha=${head.sha}&per_page=20`]))
  .workflow_runs;
const sha = head.sha.slice(0, 12);
if (runs.length === 0) {
  console.error(`${branch} at ${sha} has no ${workflow} run: the merge gate did not run for the code on ${branch}`);
  process.exit(1);
}
if (!runs.some((r) => r.status === "completed" && r.conclusion === "success")) {
  const seen = runs.map((r) => `${r.status}/${r.conclusion ?? "pending"}`).join(", ");
  console.error(`${branch} at ${sha} never passed ${workflow} (${seen}): code reached ${branch} without passing the merge gate`);
  process.exit(1);
}
console.log(`${branch} at ${sha} passed ${workflow}`);
