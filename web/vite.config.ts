import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

// Ports 5173 (dev, preview) are the ones the Playwright MCP server is allowed to open.
export default defineConfig({
  plugins: [react()],
  // In development the API is the Rust server (`cargo run --bin app -- web`, APP_BIND
  // 127.0.0.1:8080): same origin for the browser, so the session cookie works as in production.
  server: { proxy: { "/api": "http://127.0.0.1:8080" } },
  test: {
    environment: "jsdom",
    setupFiles: ["./src/test-setup.ts"],
    css: true,
    coverage: {
      provider: "v8",
      include: ["src/**/*.{ts,tsx}"],
      exclude: [
        "src/**/*.test.{ts,tsx}",
        "src/**/*.test-support.ts",
        "src/test-setup.ts",
      ],
      reporter: ["text-summary", "lcovonly"],
      reportsDirectory: "coverage",
    },
  },
});
