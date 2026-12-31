import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { drawGlass } from "./glass";
import { iconSizes, type IconSet } from "./grid";
import { letterIn } from "./letters";
import { palettes, tileColors } from "./palette";
import { findSymbol } from "./phosphor";
import { PictureError } from "./picture-error";
import { png } from "./pictures.fixture";
import { measure } from "./shape";
import { tileSvg, type IconSpec } from "./tile";

const finished = (name: string, file: string) =>
  readFileSync(new URL(`../../icons/${name}/${file}.svg`, import.meta.url), "utf8");
const drawing = (svg: string) => svg.replace(/^<svg[^>]*>/, "").replace(/^\s+/gm, "").trim();
const symbolPath = (svg: string) => svg.match(/<path d="([^"]+)" fill="url\(#paper\)"/)![1]!;

const pathOf = (name: string) => findSymbol(name)?.path ?? "";
const star: IconSpec = { kind: "symbol", path: pathOf("star"), color: "purple" };
const letter = (value: string): IconSpec => ({ kind: "letter", letter: value, color: "blue" });

describe("the glass", () => {
  it.each([
    ["gmail", "red", "default", 1024, "default"],
    ["gmail", "red", "default", 64, "default"],
    ["gmail", "red", "default", 32, "default-32"],
    ["gmail", "red", "classic", 1024, "classic"],
    ["gmail", "red", "classic", 32, "classic-32"],
    ["gmail", "red", "classic", 16, "classic-16"],
    ["docs", "blue", "default", 1024, "default"],
    ["docs", "blue", "default", 32, "default-32"],
    ["docs", "blue", "classic", 1024, "classic"],
    ["docs", "blue", "classic", 32, "classic-32"],
  ] as const)("matches the finished %s icon: %s, %s set, %i px", (name, color, set, pixels, file) => {
    const original = finished(name, file);
    const mark = { path: symbolPath(original), evenOdd: name === "docs" };
    expect(drawing(drawGlass(mark, color, set, pixels))).toBe(drawing(original));
  });

  it("puts the tile on Apple's icon grid", () => {
    const widths = { 16: 14, 32: 28, 64: 52, 128: 104, 256: 206, 512: 412, 1024: 824 };
    for (const [pixels, tile] of Object.entries(widths)) {
      const svg = tileSvg(star, "classic", Number(pixels));
      const box = svg.match(/viewBox="(\S+) (\S+) (\S+) (\S+)"/)!.slice(1).map(Number) as [number, number, number, number];
      expect(svg).toContain(`width="${pixels}" height="${pixels}"`);
      expect((100 / box[2]) * Number(pixels)).toBeCloseTo(tile, 2);
      expect(box[0]).toBeCloseTo((100 - box[2]) / 2, 3);
      expect(box[1]).toBe(box[0]);
    }
  });

  it("has a rim, an edge and a drop shadow only in the classic set", () => {
    expect(tileSvg(star, "classic", 512)).toMatch(/id="rim".*id="edge"/s);
    expect(tileSvg(star, "default", 512)).not.toMatch(/id="rim"|id="edge"/);
  });

  it("drops the soft shadow at 32 px and below", () => {
    for (const set of ["default", "classic"] as const) {
      expect(tileSvg(star, set, 64)).toContain("feGaussianBlur");
      expect(tileSvg(star, set, 32)).not.toContain("feGaussianBlur");
    }
  });
});

const placed = (spec: IconSpec, pixels = 1024, set: IconSet = "default") => {
  const svg = tileSvg(spec, set, pixels);
  const [, x, y, scale, path] = svg.match(
    /<path transform="translate\((\S+) (\S+)\) scale\((\S+)\)" d="([^"]+)" fill="url\(#paper\)"/,
  )!;
  const shape = measure(path!);
  return {
    left: Number(x) + shape.left * Number(scale),
    right: Number(x) + shape.right * Number(scale),
    top: Number(y) + shape.top * Number(scale),
    bottom: Number(y) + shape.bottom * Number(scale),
    width: (shape.right - shape.left) * Number(scale),
    height: (shape.bottom - shape.top) * Number(scale),
  };
};
const symbol = (name: string): IconSpec => ({ kind: "symbol", path: pathOf(name), color: "green" });

describe("symbols", () => {
  it("are sized by what is drawn, not by their box", () => {
    for (const name of ["square", "envelope", "star", "minus", "dots-three", "line-vertical", "text-t", "globe"]) {
      const { width, height } = placed(symbol(name));
      expect(Math.max(width, height)).toBeGreaterThan(44);
      expect(Math.max(width, height)).toBeLessThanOrEqual(60.01);
    }
  });

  it("sit near the middle", () => {
    for (const name of ["square", "play", "flag", "chat-teardrop", "map-pin"]) {
      const { left, right, top, bottom } = placed(symbol(name));
      expect(Math.abs((left + right) / 2 - 50)).toBeLessThanOrEqual(3.01);
      expect(Math.abs((top + bottom) / 2 - 50)).toBeLessThanOrEqual(3.01);
    }
    const play = placed(symbol("play"));
    expect((play.left + play.right) / 2).toBeGreaterThan(50.5);
  });

  it("are slightly larger at 32 px, with their long side on whole pixels", () => {
    for (const name of ["square", "envelope", "globe"]) {
      const large = placed(symbol(name));
      const small = placed(symbol(name), 32);
      expect(small.width * small.height).toBeGreaterThan(large.width * large.height);
      const pixels = (Math.max(small.width, small.height) * 28) / 100;
      expect(pixels).toBeCloseTo(Math.round(pixels), 1);
    }
  });

  it("fall back to the globe", () => {
    expect(tileSvg(symbol("no-such-symbol"), "default", 64)).toBe(tileSvg(symbol("globe"), "default", 64));
  });
});

describe("letters", () => {
  it("are outlines, so no font is needed", () => {
    for (const value of ["A", "z", "7", "É", "ø"]) {
      const svg = tileSvg(letter(value), "classic", 256);
      expect(svg).not.toMatch(/<text|font/);
      expect(svg).not.toBe(tileSvg({ kind: "symbol", path: pathOf("globe"), color: "blue" }, "classic", 256));
    }
  });

  it("are uppercase, taken from the start, whatever way accents are stored", () => {
    expect(tileSvg(letter("g"), "default", 64)).toBe(tileSvg(letter("G"), "default", 64));
    expect(tileSvg(letter(" gmail"), "default", 64)).toBe(tileSvg(letter("G"), "default", 64));
    expect(tileSvg(letter("e\u0301"), "default", 64)).toBe(tileSvg(letter("É"), "default", 64));
  });

  it("share one height and stay inside the tile", () => {
    expect(placed(letter("I")).height).toBeCloseTo(placed(letter("H")).height, 0);
    for (const value of ["W", "Œ", "Å", "Ç", "Q", "Ĥ"]) {
      const { left, right, top, bottom } = placed(letter(value));
      expect(Math.min(left, top, 100 - right, 100 - bottom)).toBeGreaterThan(17);
    }
  });

  it("fall back to the globe", () => {
    const globe = tileSvg({ kind: "symbol", path: pathOf("globe"), color: "blue" }, "default", 64);
    for (const value of ["", " ", "日", "&", "<", "🎉", "🇫🇷"]) {
      expect(tileSvg(letter(value), "default", 64)).toBe(globe);
    }
  });
});

describe("pictures", () => {
  const picture = (dataUrl: string, fit?: "fill" | "inset"): IconSpec => ({ kind: "picture", dataUrl, ...(fit && { fit }) });

  it("fill the tile when square", () => {
    for (const dataUrl of [png(180, 180), png(180, 178)]) {
      const svg = tileSvg(picture(dataUrl), "default", 256);
      expect(svg).toMatch(/<image x="0" y="0" width="100" height="100" preserveAspectRatio="xMidYMid slice"/);
    }
  });

  it("hide the white tile behind a filled picture, so no pale line shows at the corners", () => {
    const svg = tileSvg(picture(png(180, 180)), "default", 256);
    expect(svg).toMatch(/<g clip-path="url\(#shape\)"><rect x="0.6" y="0.6" width="98.8" height="98.8" rx="21.9" fill="#ffffff"\/><image /);
    expect(svg).not.toContain('fill="url(#tile)"');
  });

  it("are fitted whole on a white tile when not square, or when asked", () => {
    const wide = tileSvg(picture(png(300, 100)), "default", 256);
    const [, x, y, width, height] = wide.match(/<image x="(\S+)" y="(\S+)" width="(\S+)" height="(\S+)" preserveAspectRatio="xMidYMid meet"/)!.map(Number);
    expect(width! / height!).toBeCloseTo(3, 1);
    expect(x! * 2 + width!).toBeCloseTo(100, 1);
    expect(y! * 2 + height!).toBeCloseTo(100, 1);
    expect(width!).toBeLessThanOrEqual(74);
    expect(tileSvg(picture(png(50, 50), "inset"), "default", 256)).toContain("meet");
  });

  it("raise a typed error when they can't be used", () => {
    expect(() => tileSvg(picture("data:text/html,hi"), "default", 64)).toThrow(PictureError);
  });
});

describe("a graphite tile behind an inset picture", () => {
  const wide = png(300, 100);
  const draw = (tile: "white" | "graphite" | undefined, set: IconSet, fit?: "fill") =>
    tileSvg({ kind: "picture", dataUrl: wide, ...(tile && { tile }), ...(fit && { fit }) }, set, 256);

  it("uses the graphite glass, edge included", () => {
    for (const color of [palettes.graphite.tile[1], palettes.graphite.rim[0], palettes.graphite.shade]) {
      expect(draw("graphite", "classic")).toContain(color);
      expect(draw("white", "classic")).not.toContain(color);
    }
    expect(draw(undefined, "classic")).toBe(draw("white", "classic"));
  });

  it("changes nothing for a picture that fills the tile", () => {
    expect(draw("graphite", "classic", "fill")).toBe(draw("white", "classic", "fill"));
  });
});

describe("how the drawing is built", () => {
  const picture: IconSpec = { kind: "picture", dataUrl: png(180, 180) };
  const inset: IconSpec = { kind: "picture", dataUrl: png(300, 100) };
  const white: IconSpec = { kind: "letter", letter: "A", color: "white" };
  const specs = { star, letter: letter("É"), white, picture, inset };
  const sets = ["default", "classic"] as const;

  it("defines everything it refers to, once, and nothing else", () => {
    for (const spec of Object.values(specs)) {
      for (const set of sets) {
        for (const pixels of iconSizes(set)) {
          const svg = tileSvg(spec, set, pixels);
          const defined = [...svg.matchAll(/ id="([^"]+)"/g)].map((found) => found[1]);
          const used = new Set([...svg.matchAll(/url\(#([^)]+)\)/g)].map((found) => found[1]));
          expect(defined.toSorted(), `${spec.kind} ${set} ${pixels}`).toEqual([...used].toSorted());
        }
      }
    }
  });

  it("puts each layer above the one before", () => {
    const layers = (spec: IconSpec, set: IconSet) =>
      [...tileSvg(spec, set, 256).split("</defs>")[1]!.matchAll(/opacity="0\.2"|url\(#(?:tile|glow|edge|rim|sheen|paper)\)|opacity="0\.42"|<image/g)].map(
        ([found]) => ({ 'opacity="0.2"': "drop", 'opacity="0.42"': "shadow", "<image": "image" })[found] ?? found.slice(5, -1),
      );
    expect(layers(star, "classic")).toEqual(["drop", "tile", "glow", "edge", "rim", "shadow", "paper"]);
    expect(layers(star, "default")).toEqual(["tile", "glow", "shadow", "paper"]);
    expect(layers(inset, "classic")).toEqual(["drop", "tile", "glow", "image", "edge", "rim"]);
    expect(layers(inset, "default")).toEqual(["tile", "glow", "image"]);
    expect(layers(picture, "classic")).toEqual(["drop", "image", "sheen", "edge", "rim"]);
    expect(layers(picture, "default")).toEqual(["image", "sheen"]);
  });

  it("runs the light on a symbol from corner to corner of the tile, wherever the symbol sits", () => {
    for (const spec of [star, letter("W"), symbol("minus")]) {
      for (const pixels of [32, 1024]) {
        const svg = tileSvg(spec, "default", pixels);
        const [, x, y, scale] = svg.match(/translate\((\S+) (\S+)\) scale\((\S+)\)/)!.map(Number) as [number, number, number, number];
        const ends = svg.match(/id="paper"[^>]* x1="(\S+)" y1="(\S+)" x2="(\S+)" y2="(\S+)"/)!.slice(1).map(Number) as [number, number, number, number];
        const onTile = [x + ends[0] * scale, y + ends[1] * scale, x + ends[2] * scale, y + ends[3] * scale];
        [14, 0, 86, 100].forEach((end, at) => expect(onTile[at]).toBeCloseTo(end, 1));
      }
    }
  });

  it("outlines white more strongly than the colors", () => {
    const width = (spec: IconSpec, pixels: number) =>
      Number(tileSvg(spec, "classic", pixels).match(/stroke-opacity="0\.3" stroke-width="([\d.]+)"/)![1]);
    expect([width(star, 256), width(star, 32)]).toEqual([0.4, 0.4]);
    expect([width(white, 256), width(white, 32)]).toEqual([0.9, 2.2]);
    expect([width(inset, 256), width(inset, 32)]).toEqual([0.9, 2.2]);
  });

  it.each(Object.entries(specs))("still draws the approved %s", (_, spec) => {
    expect(tileSvg(spec, "classic", 256)).toMatchSnapshot("classic 256");
    expect(tileSvg(spec, "default", 32)).toMatchSnapshot("default 32");
  });
});

it("finds the first letter that can be drawn", () => {
  expect(["Gmail", " 1Password", "日本 Post", "éclair", "日本", ""].map(letterIn)).toEqual(["G", "1", "P", "É", null, null]);
});

describe("safety", () => {
  const hostile = `"/><script>alert(1)</script><x y="`;
  const elements = (svg: string) => [...new Set([...svg.matchAll(/<([a-zA-Z]+)/g)].map((match) => match[1]))].sort();

  it("lets nothing from a spec into the markup", () => {
    const specs = [
      { kind: "symbol", path: hostile, color: "red" },
      { kind: "symbol", path: pathOf("star"), color: hostile },
      { kind: "symbol", path: "__proto__", color: "constructor" },
      { kind: "letter", letter: hostile, color: "toString" },
      { kind: "picture", dataUrl: png(1, 1), fit: hostile, tile: hostile },
    ] as IconSpec[];
    for (const spec of specs) {
      const svg = tileSvg(spec, "classic", 256);
      expect(svg).not.toContain("script");
      expect(svg).not.toMatch(/undefined|NaN/);
      expect(elements(svg)).toEqual(expect.not.arrayContaining(["script", "x"]));
    }
    expect(() => tileSvg({ kind: "picture", dataUrl: `data:image/png;base64,${hostile}` }, "default", 64)).toThrow(PictureError);
  });
});

it("draws every color, set and size", () => {
  expect(iconSizes("default")).toEqual([32, 64, 128, 256, 512, 1024]);
  expect(iconSizes("classic")).toEqual([16, 32, 64, 128, 256, 512, 1024]);
  for (const color of tileColors) {
    for (const set of ["default", "classic"] as const) {
      for (const pixels of iconSizes(set)) {
        expect(tileSvg({ kind: "symbol", path: pathOf("star"), color }, set, pixels)).toMatch(/^<svg [^>]+>[^]+<\/svg>$/);
      }
    }
  }
});
