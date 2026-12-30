import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";

const library = fileURLToPath(new URL("node_modules/@duckduckgo/autoconsent/lib", import.meta.url));

export default defineConfig({ resolve: { alias: { autoconsent: library } } });
