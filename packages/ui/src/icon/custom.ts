import { apca, fade, toRgb } from "../contrast";
import { palettes, type Color, type HexColor, type Palette } from "./palette";

type Paper = Palette["paper"];
type Rgb = ReturnType<typeof toRgb>;

export const isCustomColor = (value: unknown): value is HexColor =>
  typeof value === "string" && /^#[0-9a-f]{6}$/.test(value);

const clamp = (value: number) => Math.min(1, Math.max(0, value));
const toLinear = (value: number) => (value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4);
const fromLinear = (value: number) => (value <= 0.0031308 ? value * 12.92 : 1.055 * value ** (1 / 2.4) - 0.055);

/** Lightness, chroma and hue in OKLCH. */
function toOklch(hex: string) {
  const [red, green, blue] = toRgb(hex).map((value) => toLinear(value / 255)) as Rgb;
  const long = Math.cbrt(0.4122214708 * red + 0.5363325363 * green + 0.0514459929 * blue);
  const medium = Math.cbrt(0.2119034982 * red + 0.6806995451 * green + 0.1073969566 * blue);
  const short = Math.cbrt(0.0883024619 * red + 0.2817188376 * green + 0.6299787005 * blue);
  const a = 1.9779984951 * long - 2.428592205 * medium + 0.4505937099 * short;
  const b = 0.0259040371 * long + 0.7827717662 * medium - 0.808675766 * short;
  return {
    lightness: 0.2104542553 * long + 0.793617785 * medium - 0.0040720468 * short,
    chroma: Math.hypot(a, b),
    hue: Math.atan2(b, a),
  };
}

function linearOf(lightness: number, chroma: number, hue: number): Rgb {
  const a = chroma * Math.cos(hue);
  const b = chroma * Math.sin(hue);
  const long = (lightness + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const medium = (lightness - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const short = (lightness - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    4.0767416621 * long - 3.3077115913 * medium + 0.2309699292 * short,
    -1.2684380046 * long + 2.6097574011 * medium - 0.3413193965 * short,
    -0.0041960863 * long - 0.7034186147 * medium + 1.707614701 * short,
  ];
}

const isShown = (color: Rgb) => color.every((value) => value >= -0.0001 && value <= 1.0001);

/** Gives up chroma, never lightness or hue, for what a screen can't show. */
function toHex(lightness: number, chroma: number, hue: number): HexColor {
  const light = clamp(lightness);
  let [low, high] = [0, chroma];
  if (!isShown(linearOf(light, high, hue))) {
    for (let step = 0; step < 16; step += 1) {
      const middle = (low + high) / 2;
      if (isShown(linearOf(light, middle, hue))) low = middle;
      else high = middle;
    }
    high = low;
  }
  const pairs = linearOf(light, high, hue).map((value) =>
    Math.round(fromLinear(clamp(value)) * 255)
      .toString(16)
      .padStart(2, "0"),
  );
  return `#${pairs.join("")}`;
}

/** The two marks a tile can have: white with a hint of the tile, or nearly black with one. */
export function papers(color: string): { light: Paper; dark: Paper } {
  const { lightness, chroma, hue } = toOklch(color);
  // Only a very light tile can take the softer dark of the white tile.
  const soft = clamp((lightness - 0.75) / 0.2);
  const tint = Math.min(0.03, chroma * 0.25);
  return {
    light: ["#ffffff", toHex(0.955, Math.min(0.02, chroma * 0.1), hue)],
    dark: [toHex(0.24 + 0.16 * soft, tint, hue), toHex(0.13 + 0.14 * soft, tint, hue)],
  };
}

const mix = (from: Rgb, to: Rgb, amount: number) => fade(to, from, clamp(amount));

function along<T>(stops: [number, T][], at: number, between: (from: T, to: T, amount: number) => T): T {
  const next = stops.findIndex(([offset]) => offset >= at);
  if (next === -1) return stops.at(-1)![1];
  if (next === 0) return stops[0]![1];
  const [[start, from], [end, to]] = [stops[next - 1]!, stops[next]!];
  return between(from, to, (at - start) / (end - start));
}

/**
 * The lowest APCA contrast that a mark has against the tile as it is drawn behind it, gradient and
 * glow included, over the middle of the tile where marks sit.
 */
export function markContrast({ tile, glow }: Palette, paper: Paper): number {
  const base: [number, Rgb][] = [[0, toRgb(tile[0])], [0.5, toRgb(tile[1])], [1, toRgb(tile[2])]];
  const light: [number, [Rgb, number]][] = [
    [0, [toRgb(glow[0]), 0.6]],
    [0.45, [toRgb(glow[1]), 0.25]],
    [1, [toRgb(glow[2]), 0]],
  ];
  const [top, bottom] = [toRgb(paper[0]), toRgb(paper[1])];
  let lowest = Infinity;
  for (let x = 22; x <= 78; x += 7) {
    for (let y = 22; y <= 78; y += 7) {
      const at = clamp(((x - 14) * 72 + y * 100) / (72 * 72 + 100 * 100));
      const [shine, amount] = along(light, Math.hypot(x - 62, y - 108) / 64, ([one, less], [other, more], part) => [
        mix(one, other, part),
        less + (more - less) * part,
      ]);
      const ground = mix(along(base, at, mix), shine, amount);
      lowest = Math.min(lowest, apca(mix(ground, mix(top, bottom, at), 1 - 0.03 * at), ground));
    }
  }
  return lowest;
}

/**
 * A palette like the ten, from one color. The chosen color is the middle of the tile, and the
 * others keep the distances in OKLCH that they have in the ten.
 */
function derive(color: HexColor): Palette {
  const { lightness, chroma, hue } = toOklch(color);
  const shift = (by: number, strength: number) => toHex(lightness + by, chroma * strength, hue);
  const glow = Math.min(0.13, (1 - lightness) * 0.4);
  const rim = (usual: number, gap: number, strength: number) =>
    toHex(Math.max(usual, 1 - (1 - lightness) * gap), chroma * strength, hue);
  const ground = {
    tile: [shift(0.05, 0.94), color, shift(-0.035, 1.07)],
    glow: [shift(glow, 0.77), shift(glow * 0.9, 0.79), shift(glow * 0.55, 0.89)],
  } satisfies Partial<Palette>;
  const palette: Palette = {
    ...ground,
    rim: [rim(0.92, 0.2, 0.18), rim(0.845, 0.39, 0.37), rim(0.875, 0.31, 0.29)],
    shade: "",
    line: toHex(Math.min(lightness * 0.57, 0.37), chroma * 0.55, hue),
    paper: ["", ""],
  };
  const { light, dark } = papers(color);
  const isDark = markContrast(palette, dark) > markContrast(palette, light);
  palette.paper = isDark ? dark : light;
  palette.shade = shift(isDark ? -0.3 : -0.15, 0.9);
  const [red, green, blue] = toRgb(color).map((value) => toLinear(value / 255)) as Rgb;
  if (0.2126 * red + 0.7152 * green + 0.0722 * blue > 0.75) palette.outline = palettes.white.outline;
  return palette;
}

export function paletteFor(color: Color): Palette {
  if (Object.hasOwn(palettes, color)) return palettes[color as keyof typeof palettes];
  return isCustomColor(color) ? derive(color) : palettes.graphite;
}
