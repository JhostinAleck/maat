import { defineConfig } from "vite";

export default defineConfig({
  root: "e2e/app",
  server: { host: "127.0.0.1", port: 4319, strictPort: true },
  logLevel: "error",
});
