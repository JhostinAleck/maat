import { defineConfig, devices } from "@playwright/test";

export default defineConfig({
  testDir: "e2e",
  fullyParallel: true,
  reporter: "line",
  use: { baseURL: "http://127.0.0.1:4319" },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"] } }],
  webServer: {
    command: "pnpm exec vite --config e2e/vite.config.ts",
    url: "http://127.0.0.1:4319",
    reuseExistingServer: false,
    timeout: 60_000,
  },
});
