import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "vitest";

const folder = join(import.meta.dirname, ".");
const moves = /(?:^|[\s;{])(?:-webkit-)?(?:transition|animation|scroll-behavior|view-transition-name)[\w-]*\s*:/;
const allowed = /@media \(prefers-reduced-motion: no-preference\) \{[^]*?\n\}/g;

test("nothing moves unless the Mac allows motion", () => {
  const files = readdirSync(folder, { recursive: true, encoding: "utf8" }).filter((name) => name.endsWith(".css"));
  expect(files).toContain("motion.css");
  expect(readFileSync(join(folder, "motion.css"), "utf8")).toMatch(moves);
  for (const file of files) {
    expect(readFileSync(join(folder, file), "utf8").replace(allowed, ""), file).not.toMatch(moves);
  }
});

test("the glass stands still as well, whatever the kit's own rules say", () => {
  const css = readFileSync(join(folder, "../../../packages/glass/glass.css"), "utf8");
  const still = /@media \(prefers-reduced-motion: reduce\) \{([^]*?)\n\}/.exec(css)![1]!;
  for (const part of ["[data-glass-host]", "[data-glass-host] *", "[data-glass-popup]", "[data-glass-popup] *"]) expect(still).toContain(part);
  expect(still).toMatch(/animation: none !important;\s+transition: none !important;/);
  const stillAnyway = css.replace(allowed, "").replace(/@media \(prefers-reduced-motion: reduce\) \{[^]*?\n\}/, "");
  expect(stillAnyway).not.toMatch(moves);
});

test("no code moves anything past that check", () => {
  const source = join(folder, "..");
  const moving = /\.animate\(|startViewTransition|behavior:\s*["']smooth|\btransition\b\s*[:=]|animation(?:Name)?\s*[:=]|requestAnimationFrame/;
  const code = readdirSync(source, { recursive: true, encoding: "utf8" }).filter((name) => /(?<!\.test)\.tsx?$/.test(name));
  expect(code).toContain("App.tsx");
  for (const file of code) expect(readFileSync(join(source, file), "utf8"), file).not.toMatch(moving);
});
