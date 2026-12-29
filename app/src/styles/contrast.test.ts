import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "vitest";

const read = (name: string) => readFileSync(join(import.meta.dirname, name), "utf8");

test("Increase contrast draws every faint line and button edge in the edge color", () => {
  const more = /@media \(prefers-contrast: more\) \{[^]*?\n\}/.exec(read("contrast.css"))?.[0] ?? "";
  expect(more).toContain("--line: var(--edge);");
  expect(more).toMatch(/\.button:not\(\.is-main\) \{\s+box-shadow: inset 0 0 0 1px var\(--edge\);/);
  expect(read("index.css")).toContain('@import "./contrast.css";');
});
