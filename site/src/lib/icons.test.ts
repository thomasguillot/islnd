import { tileSvg } from "@islnd/ui/tile";
import { expect, it } from "vitest";
import { demo } from "./demo";
import { iconUri } from "./icons";
import { symbolOf } from "./symbols";

const spec = { kind: "letter", letter: "A", color: "red" } as const;
const read = (uri: string) => decodeURIComponent(uri.slice(uri.indexOf(",") + 1)).replace(/'/g, '"');

it("finds in the package's drawing everything it rewrites", () => {
  const drawn = tileSvg(spec, "default", 1024);
  for (const part of ['viewBox="', ' width="1024"', '<linearGradient id="tile"', '<radialGradient id="glow"', "translate(0 2.4)"]) {
    expect(drawn).toContain(part);
  }
});

it("makes room around the tile", () => {
  const svg = read(iconUri(spec));
  expect(svg).toContain('viewBox="-12.136 -12.136 124.272 124.272"');
  expect(svg).not.toContain('width="1024"');
});

it("keeps the light from above on a turned tile", () => {
  const svg = read(iconUri(spec, "default", -8));
  expect(svg).toContain('<linearGradient id="tile" gradientTransform="rotate(8 50 50)"');
  expect(svg).toContain('<radialGradient id="glow" gradientTransform="rotate(8 50 50)"');
  expect(svg).toContain("translate(-0.33 2.38)");
});

it("draws the stamp, not the stand-in for a symbol it can't read", () => {
  const stamp = tileSvg({ kind: "symbol", path: symbolOf(demo.symbol).path, color: "red" }, "classic", 1024);
  expect(stamp).not.toBe(tileSvg({ kind: "symbol", path: "", color: "red" }, "classic", 1024));
});
