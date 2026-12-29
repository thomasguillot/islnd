import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "vitest";

const read = (name: string) => readFileSync(join(import.meta.dirname, name), "utf8");
const rule = (css: string, selector: string) => new RegExp(`(?:^|\\n)${selector} \\{[^}]*\\}`).exec(css)?.[0] ?? "";

test("a line stands at the foot of every sheet for as long as there is more below", () => {
  const css = read("sheet.css");
  const marked = rule(css, "\\.sheet,\\n\\.sheet-body,\\n\\.picker");
  expect(marked).toContain("linear-gradient(var(--bg), var(--bg)) bottom / 100% 1px no-repeat local,");
  expect(marked).toContain("linear-gradient(var(--edge), var(--edge)) bottom / 100% 1px no-repeat scroll,");
  expect(marked).toContain("scroll-padding-block: 1.5rem;");
  expect(css).not.toContain("transparent");
});

test("a switch that can't be used yet is hollow", () => {
  const css = read("fields.css");
  const track = rule(css, "\\.switch:disabled");
  expect(track).toContain("background: none;");
  expect(track).toContain("box-shadow: inset 0 0 0 1px var(--sub);");
  expect(rule(css, "\\.switch:disabled::before")).toContain("background: var(--sub);");
});
