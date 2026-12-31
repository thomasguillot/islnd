import { describe, expect, it } from "vitest";
import { apca, toRgb } from "../contrast";
import { isCustomColor, markContrast, paletteFor, papers } from "./custom";
import { palettes, sampleOf, tileColors } from "./palette";
import { tileSvg } from "./tile";

const hex = (red: number, green: number, blue: number) =>
  `#${[red, green, blue].map((value) => value.toString(16).padStart(2, "0")).join("")}` as const;
const steps = [0, 17, 34, 51, 68, 85, 102, 119, 136, 153, 170, 187, 204, 221, 238, 255];
const sweep = [
  ...steps.flatMap((red) => steps.flatMap((green) => steps.map((blue) => hex(red, green, blue)))),
  ...Array.from({ length: 256 }, (_, gray) => hex(gray, gray, gray)),
];
const isDarkMark = (paper: [string, string]) => apca(toRgb(paper[0]), toRgb("#ffffff")) > 45;

describe("a custom color", () => {
  it("is strictly #rrggbb in small letters", () => {
    expect(["#000000", "#a1b2c3"].every(isCustomColor)).toBe(true);
    const wrong = ["#FFF", "#fff", "#A1B2C3", "a1b2c3", "#a1b2c3 ", "#a1b2c34", "#a1b2cg", 'red"/>', null, 3];
    expect(wrong.filter(isCustomColor)).toEqual([]);
  });

  it("is the color of the tile itself, sample included", () => {
    for (const color of ["#ffee00", "#000000", "#ffffff", "#808080", "#ff0000", "#3366cc"] as const) {
      expect(paletteFor(color).tile[1]).toBe(color);
      expect(sampleOf(color)).toBe(color);
    }
  });

  it("gets a whole palette of colors", () => {
    for (const color of sweep) {
      const { tile, glow, rim, shade, line, paper } = paletteFor(color);
      for (const one of [...tile, ...glow, ...rim, shade, line, ...paper]) expect(one).toMatch(/^#[0-9a-f]{6}$/);
    }
  });

  it("has a light or a dark mark, whichever stands out more", () => {
    for (const color of sweep) {
      const palette = paletteFor(color);
      const { light, dark } = papers(color);
      const best = Math.max(markContrast(palette, light), markContrast(palette, dark));
      expect(markContrast(palette, palette.paper), color).toBe(best);
    }
  });

  it("never leaves the mark faint", () => {
    let lowest = 200;
    for (const color of sweep) lowest = Math.min(lowest, markContrast(paletteFor(color), paletteFor(color).paper));
    expect(lowest).toBeGreaterThanOrEqual(45);
  });

  it("has a dark mark on light tiles and a light one on dark tiles", () => {
    for (const color of ["#ffffff", "#fdfdfd", "#ffee00", "#00ffcc", "#cccccc"] as const) {
      expect(isDarkMark(paletteFor(color).paper), color).toBe(true);
    }
    for (const color of ["#000000", "#111111", "#0000ff", "#7a1fa2", "#666666"] as const) {
      expect(isDarkMark(paletteFor(color).paper), color).toBe(false);
    }
  });

  it("outlines light tiles as white is outlined", () => {
    for (const color of ["#ffffff", "#f7f7f7", "#fff9d0", "#ffee00"] as const) {
      expect(paletteFor(color).outline, color).toEqual(palettes.white.outline);
    }
    for (const color of ["#000000", "#808080", "#2f6fde"] as const) expect(paletteFor(color).outline).toBeUndefined();
  });

  it("goes into the drawing only when it is well formed", () => {
    const draw = (color: string) =>
      tileSvg({ kind: "letter", letter: "A", color: color as "#000000" }, "classic", 256);
    expect(draw("#123456")).toContain('stop-color="#123456"');
    for (const wrong of ['#12345"/><script>', "#123456\n", "#fff", "constructor"]) {
      expect(draw(wrong)).toBe(draw("graphite"));
    }
  });
});

describe("the ten colors", () => {
  it.each(tileColors)("%s already has the mark that stands out more", (color) => {
    const palette = palettes[color];
    const { light, dark } = papers(palette.tile[1]);
    const other = isDarkMark(palette.paper) ? light : dark;
    expect(markContrast(palette, palette.paper)).toBeGreaterThan(markContrast(palette, other));
  });

  it.each(tileColors)("%s is drawn from its own palette", (color) => {
    expect(paletteFor(color)).toBe(palettes[color]);
  });
});
