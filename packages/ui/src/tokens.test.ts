import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, test } from "vitest";
import { apca, fade, toRgb, wcag } from "./contrast";

const css = readFileSync(new URL("../tokens.css", import.meta.url), "utf8");
const [light = "", dark = ""] = css.split("@media (prefers-color-scheme: dark)");
const translucent = ["pill-light", "pill-shadow", "glass-hover", "glass-dim", "glass-shadow", "glass-bead"];
const setByScripts = ["--progress", "--hue", "--chosen", "--across", "--down"];
const isPlain = /^(?:-?[\d.]+(?:px|rem|em|%)?|"[^#]*|-apple-system.*)$/;

function colorsIn(block: string) {
  const colors: Record<string, string> = {};
  for (const [, name, value] of block.matchAll(/--([\w-]+):\s*([^;]+);/g)) {
    if (translucent.includes(name!)) continue;
    if (/^#(?:[\da-f]{3}|[\da-f]{6})$/i.test(value!)) colors[name!] = value!;
    else if (!isPlain.test(value!)) throw new Error(`--${name} has a color this check can't read: ${value}`);
  }
  return colors;
}

const faded = Number(/--faded: ([\d.]+);/.exec(css)?.[1]);
const themes = { light: colorsIn(light), dark: { ...colorsIn(light), ...colorsIn(dark) } };

/** What it is used for, with the lowest APCA contrast (Lc) and WCAG 2 ratio it may have. */
const uses = {
  body: { lc: 90, ratio: 4.5 },
  text: { lc: 75, ratio: 4.5 },
  shape: { lc: 45, ratio: 3 },
  disabled: { lc: 30, ratio: 1, opacity: faded },
  grayed: { lc: 30, ratio: 1 },
};

const pairs: [front: string, ground: string, use: keyof typeof uses][] = [
  ["ink", "bg", "body"],
  ["ink", "soft", "text"],
  ["ink", "hover", "text"],
  ["on-ink", "ink", "text"],
  ["sub", "bg", "text"],
  ["sub", "soft", "text"],
  ["bad", "bg", "text"],
  ["bad", "soft", "text"],
  ["bad", "hover", "text"],
  ["on-accent", "accent", "text"],
  ["on-accent", "accent-hover", "text"],
  ["accent", "bg", "shape"],
  ["accent", "soft", "shape"],
  ["edge", "bg", "shape"],
  ["knob", "edge", "shape"],
  ["knob", "accent", "shape"],
  ["ink", "soft", "disabled"],
  ["bad", "soft", "disabled"],
  ["bad", "bg", "disabled"],
  ["on-accent", "accent", "disabled"],
  ["sub", "bg", "disabled"],
  ["row-ink", "row", "body"],
  ["row-ink", "bg", "body"],
  ["row-ink", "track", "text"],
  ["row-ink", "pill-top", "text"],
  ["row-ink", "pill-bottom", "text"],
  ["row-sub", "row", "text"],
  ["row-sub", "bg", "text"],
  ["row-sub", "track", "text"],
  ["row-bad", "row", "text"],
  ["row-edge", "row", "shape"],
  ["edge", "row", "grayed"],
  ["glass-bad", "bg", "text"],
  ["glass-edge", "bg", "shape"],
  ["glass-on", "bg", "shape"],
  ["glass-off", "bg", "grayed"],
  ["ink", "glass-track", "text"],
  ["ink", "glass-chosen", "text"],
];
const decorative = ["line", "track-edge"];

describe.each(Object.entries(themes))("%s", (_, colors) => {
  test.each(pairs)("%s on %s, as %s", (front, ground, use) => {
    const { lc, ratio, opacity = 1 } = { opacity: 1, ...uses[use] };
    const page = toRgb(colors.bg!);
    const [text, under] = [front, ground].map((name) => fade(toRgb(colors[name]!), page, opacity));
    expect(apca(text!, under!)).toBeGreaterThanOrEqual(lc);
    expect(wcag(text!, under!)).toBeGreaterThanOrEqual(ratio);
  });
});

test("every color is either checked or only decoration", () => {
  const checked = new Set([...pairs.flatMap(([front, ground]) => [front, ground]), ...decorative]);
  expect([...checked].sort()).toEqual(Object.keys(themes.light).sort());
  expect(Object.keys(themes.light)).toEqual(expect.arrayContaining(Object.keys(colorsIn(dark))));
});

test("a color it can't read is a failure, not a gap", () => {
  for (const color of ["rgb(0 0 0)", "oklch(50% 0 0)", "gray", "#11223344", "var(--ink)"]) {
    expect(() => colorsIn(`--new: ${color};`), color).toThrow("--new");
  }
});

test("the measure matches APCA's published values", () => {
  expect(apca(toRgb("#888"), toRgb("#fff"))).toBeCloseTo(63.06, 1);
  expect(apca(toRgb("#fff"), toRgb("#888"))).toBeCloseTo(68.54, 1);
  expect(apca(toRgb("#000"), toRgb("#aaa"))).toBeCloseTo(58.15, 1);
});

const sheetsIn = (folder: string) =>
  readdirSync(new URL(folder, import.meta.url))
    .filter((name) => /\.(css|html)$/.test(name))
    .map((name) => readFileSync(new URL(`${folder}${name}`, import.meta.url), "utf8"));

test.each([
  ["the app", sheetsIn("../../../app/src/styles/")],
  ["the top row", sheetsIn("../../../runtime/ui/")],
  [
    "our pages in a site's view",
    ["src/notice.html", "ui/glass.css"].map((file) => readFileSync(new URL(`../../../runtime/${file}`, import.meta.url), "utf8")),
  ],
])("%s asks only for tokens that exist", (_, sheets) => {
  const all = [css, ...sheets].join("\n");
  const defined = new Set([...all.matchAll(/(--[\w-]+)\s*:/g)].map(([, name]) => name));
  const asked = [...all.matchAll(/var\((--[\w-]+)\s*[),]/g)].map(([, name]) => name!);
  expect(asked.filter((name) => !defined.has(name) && !setByScripts.includes(name))).toEqual([]);
});

test.each(Object.entries(themes))("%s: a hollow switch is seen, and told from one that is off", (_, colors) => {
  const [bg, edge, sub] = [colors.bg!, colors.edge!, colors.sub!].map(toRgb);
  const hollow = fade(sub!, bg!, faded);
  expect(apca(hollow, bg!)).toBeGreaterThanOrEqual(uses.disabled.lc);
  expect(apca(edge!, bg!)).toBeGreaterThanOrEqual(uses.shape.lc);
});
