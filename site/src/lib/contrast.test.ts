import { readFileSync } from "node:fs";
import { expect, it } from "vitest";
import { apca, toRgb } from "../../../packages/ui/src/contrast.fixture";

const css = readFileSync(new URL("../components/base.css", import.meta.url), "utf8");
const color = (name: string) => toRgb(new RegExp(`--${name}: (#[0-9a-f]{6});`).exec(css)![1]!);

it.each(["deep", "shelf"])("reads the facts line on the %s water", (water) => {
  expect(apca(color("on-water-muted"), color(water))).toBeGreaterThanOrEqual(75);
});
