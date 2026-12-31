import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "vitest";

const read = (name: string) => readFileSync(join(import.meta.dirname, name), "utf8");

test("Increase contrast draws every faint line and glass edge in the edge color", () => {
  const more = (css: string) => /@media \(prefers-contrast: more\) \{[^]*?\n\}/.exec(css)?.[0] ?? "";
  expect(more(read("contrast.css"))).toContain("--line: var(--edge);");
  expect(read("index.css")).toContain('@import "./contrast.css";');
  const glass = more(read("../../../packages/glass/glass.css"));
  for (const part of ["pane", "card", "menu", "choice", "button:not(.is-main)"]) expect(glass).toContain(`.glass-${part}::after`);
  expect(glass).toContain("border: 1px solid var(--edge);");
});
