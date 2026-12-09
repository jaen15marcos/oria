import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

// Ports 5173 (dev, preview) are the ones the Playwright MCP server is allowed to open.
export default defineConfig({
  plugins: [react()],
  test: {
    environment: "jsdom",
    setupFiles: ["./src/test-setup.ts"],
    css: true,
    coverage: {
      provider: "v8",
      include: ["src/**/*.{ts,tsx}"],
      exclude: ["src/**/*.test.{ts,tsx}", "src/test-setup.ts"],
      reporter: ["text-summary", "lcovonly"],
      reportsDirectory: "coverage",
    },
  },
});
