import { readFileSync } from "node:fs";
import { join } from "node:path";
import { render } from "@testing-library/react";
import { createElement } from "react";
import { expect, test, vi } from "vitest";
import { Scroller } from "../sheets/Scroller";

const read = (name: string) => readFileSync(join(import.meta.dirname, name), "utf8");
const rule = (css: string, selector: string) => new RegExp(`(?:^|\\n)${selector} \\{[^}]*\\}`).exec(css)?.[0] ?? "";

test("a sheet fades at its foot only for as long as there is more below", () => {
  expect(rule(read("sheet.css"), "\\[data-more\\]")).toContain("mask-image: linear-gradient(to top, transparent, black 1.5rem);");
  expect(rule(read("sheet.css"), "\\.sheet-all,\\n\\.sheet-body")).toContain("scroll-padding-block: 1.5rem;");

  vi.spyOn(Element.prototype, "scrollHeight", "get").mockReturnValue(300);
  const height = vi.spyOn(Element.prototype, "clientHeight", "get").mockReturnValue(200);
  const { container } = render(createElement(Scroller, { className: "sheet-body", children: "words" }));
  const box = container.firstElementChild!;
  const isFading = () => box.hasAttribute("data-more");
  expect(isFading()).toBe(true);
  for (const [top, wanted] of [[99.5, false], [40, true], [100, false]] as const) {
    box.scrollTop = top;
    box.dispatchEvent(new Event("scroll", { bubbles: true }));
    expect(isFading()).toBe(wanted);
  }
  height.mockReturnValue(300);
  box.scrollTop = 0;
  box.dispatchEvent(new Event("scroll", { bubbles: true }));
  expect(isFading()).toBe(false);
  vi.restoreAllMocks();
});

test("a switch that can't be used yet is hollow", () => {
  const css = read("../../../packages/glass/glass.css");
  expect(rule(css, "\\.glass-switch button:disabled canvas,\\n\\.glass-switch button:disabled > span")).toContain("visibility: hidden;");
  expect(rule(css, "\\.glass-switch button:disabled::before")).toContain("border-color: var(--sub);");
  expect(rule(css, "\\.glass-switch button:disabled::after")).toContain("background: var(--sub);");
});
