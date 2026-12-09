import { execFileSync } from "node:child_process";
import type { Page } from "@playwright/test";
import { expect, test } from "./fixture";

export interface Edge {
  from: string;
  event: string;
  to: string;
  guard?: string | null;
}

export interface TestPath {
  covers: Edge;
  steps: Edge[];
}

export type Action = (page: Page) => Promise<void>;

export interface ReplayOptions {
  machine: string;
  start: Action;
  actions: Record<string, Action>;
  currentState: (page: Page) => Promise<string>;
  paths?: TestPath[];
}

const AUTOMATIC = /^(always|done|after:|invoke\.done:|invoke\.error:)/;

export function loadPaths(machineFile: string): TestPath[] {
  const bin = process.env.MAAT_BIN ?? "maat";
  const out = execFileSync(bin, ["machine", "paths", machineFile, "--format", "json"], {
    encoding: "utf8",
  });
  return JSON.parse(out) as TestPath[];
}

export function replayPaths(options: ReplayOptions): void {
  const paths = options.paths ?? loadPaths(options.machine);
  for (const path of paths) {
    const { covers } = path;
    test(`${covers.from} --${covers.event}--> ${covers.to}`, async ({ page }) => {
      await options.start(page);
      for (const step of path.steps) {
        const action = options.actions[step.event];
        if (action) await action(page);
        else if (!AUTOMATIC.test(step.event)) throw new Error(`no action for event ${step.event}`);
        await expect
          .poll(() => options.currentState(page), { message: `after ${step.event}` })
          .toBe(step.to);
      }
    });
  }
}
