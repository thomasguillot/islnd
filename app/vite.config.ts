import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [react()],
  // The symbols alone are 700 kB. They are loaded from the app itself, and only with the icon picker.
  build: { target: "safari16", modulePreload: { polyfill: false }, chunkSizeWarningLimit: 800 },
  test: { environment: "jsdom", setupFiles: "src/test/setup.ts", include: ["src/**/*.test.{ts,tsx}"] },
});
