import { existsSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { expect, test } from "vitest";
import known from "../../../crates/islnd-core/tests/known.json";
import paths from "../data/preset-symbols.json";
import { tileColors } from "./icon/palette";
import { findSymbol } from "./icon/phosphor";
import { presetPicture, presets } from "./presets";

test("every preset can be drawn and has an address of its own", () => {
  for (const { slug, name, url, symbol, color } of presets) {
    expect(paths[symbol], slug).toBe(findSymbol(symbol)!.path);
    expect(tileColors, slug).toContain(color);
    expect(new URL(url).href, slug).toBe(url);
    expect(url).toMatch(/^https:/);
    expect(slug).toMatch(/^[a-z]+$/);
    expect(name.trim()).toBe(name);
  }
  for (const field of ["slug", "name", "url"] as const) {
    expect(new Set(presets.map((preset) => preset[field])).size).toBe(presets.length);
  }
});

// The core knows by the same list what an app can do before it has been opened.
test("what a site does is what the core knows of it", () => {
  const listed = presets.map(({ url, supports }) => [url, !!supports?.notifications, !!supports?.unreadCount]);
  expect(listed).toEqual(known);
});

test("no preset uses a brand's logo", () => {
  for (const { slug, symbol } of presets) expect(symbol, slug).not.toMatch(/-logo/);
});

test("the four for the first launch come first", () => {
  expect(presets.slice(0, 4).map((preset) => preset.name)).toEqual(["Gmail", "Docs", "Calendar", "Drive"]);
});

test("Gmail and Docs keep their finished icons and the others are drawn", () => {
  for (const preset of presets) {
    const picture = presetPicture(preset);
    if (["gmail", "docs"].includes(preset.slug)) expect(existsSync(fileURLToPath(picture)), preset.slug).toBe(true);
    else expect(picture).toMatch(/^data:image\/svg\+xml/);
  }
});
