import { appendFile, mkdir } from "node:fs/promises";
import { join } from "node:path";
import { test as base, expect } from "@playwright/test";
import type { TraceStep } from "./trace";

export const TRACE_DIR_ENV = "MAAT_TRACE_DIR";

export const test = base.extend<{ maatTrace: undefined }>({
  maatTrace: [
    async ({ page }, use, testInfo) => {
      await use(undefined);
      const dir = process.env[TRACE_DIR_ENV];
      if (!dir || page.isClosed()) return;
      const steps = await page
        .evaluate(() => globalThis.__MAAT_TRACE__ ?? [])
        .catch((): TraceStep[] => []);
      if (steps.length === 0) return;
      await mkdir(dir, { recursive: true });
      const file = join(dir, `${String(testInfo.workerIndex)}-${testInfo.testId}.jsonl`);
      await appendFile(file, steps.map((s) => JSON.stringify(s)).join("\n") + "\n");
    },
    { auto: true },
  ],
});

export { expect };
