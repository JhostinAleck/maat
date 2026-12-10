import { readFile, writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { compileFromFile } from "json-schema-to-typescript";

const schemas = [
    "evidence",
    "gate",
    "decision",
    "check-report",
    "gate-report",
    "explanation",
    "feature-map",
    "machine-overview",
    "policy-view",
    "policy-edit-request",
    "policy-edit-result",
];
const check = process.argv.includes("--check");
const root = new URL("../", import.meta.url);
const stale = [];

for (const name of schemas) {
    const source = fileURLToPath(new URL(`../schemas/${name}.schema.json`, root));
    const target = new URL(`src/generated/${name}.ts`, root);
    const compiled = await compileFromFile(source, {
        bannerComment: "",
        additionalProperties: false,
        strictIndexSignatures: true,
        style: { singleQuote: false, semi: true },
    });
    const generated = compiled.replace(/^\s*\/\*\*[\s\S]*?\*\/\n/gm, "");
    const current = await readFile(target, "utf8").catch(() => "");
    if (current === generated) continue;
    if (check) stale.push(name);
    else await writeFile(target, generated);
}

if (stale.length > 0) {
    console.error(`generated types out of date (${stale.join(", ")}): run pnpm types`);
    process.exit(1);
}
