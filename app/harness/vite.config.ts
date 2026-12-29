import { fileURLToPath } from "node:url";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

const here = (path: string) => fileURLToPath(new URL(path, import.meta.url));

export default defineConfig({
  root: here("."),
  cacheDir: here("../node_modules/.vite-harness"),
  plugins: [react()],
  resolve: {
    alias: {
      "@tauri-apps/api/core": here("fake-backend.ts"),
      "@tauri-apps/api/event": here("fake-backend.ts"),
    },
  },
  server: { host: "127.0.0.1", port: 5187, strictPort: true, fs: { allow: [here("../..")] } },
});
