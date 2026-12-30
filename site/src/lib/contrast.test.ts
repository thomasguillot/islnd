import { readFileSync } from "node:fs";
import { expect, it } from "vitest";
import { apca, toRgb } from "../../../packages/ui/src/contrast";

const css = readFileSync(new URL("../components/base.css", import.meta.url), "utf8");
const color = (name: string) => toRgb(new RegExp(`--${name}: (#[0-9a-f]{6});`).exec(css)![1]!);

it.each(["deep", "shelf"])("reads the facts line on the %s water", (water) => {
  expect(apca(color("on-water-muted"), color(water))).toBeGreaterThanOrEqual(75);
});

it.each(["accent", "glass-edge", "glass-bad"])("has the app's color for %s", (name) => {
  const tokens = readFileSync(new URL("../../../packages/ui/tokens.css", import.meta.url), "utf8");
  expect(color(name)).toEqual(toRgb(new RegExp(`--${name}: (#[0-9a-f]{6});`).exec(tokens)![1]!));
});

it("reads the quiet text in a window", () => {
  expect(apca(color("window-muted"), toRgb("#ffffff"))).toBeGreaterThanOrEqual(75);
});

it.each(["ink", "muted", "error"])("reads %s on the sand", (name) => {
  expect(apca(color(name), color("dry-sand"))).toBeGreaterThanOrEqual(75);
});
