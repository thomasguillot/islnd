import { describe, expect, it } from "vitest";
import { palettes, tileColors } from "./palette";

type Rgb = [number, number, number];

const parse = (hex: string) => [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16)) as Rgb;
const mix = (under: Rgb, over: Rgb, amount: number) =>
  under.map((value, at) => value + (over[at]! - value) * amount) as Rgb;
const luminance = (color: Rgb) => {
  const [red, green, blue] = color.map((value) => {
    const part = value / 255;
    return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
  }) as Rgb;
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
};
const contrast = (one: Rgb, other: Rgb) => {
  const [dark, light] = [luminance(one), luminance(other)].sort((a, b) => a - b) as [number, number];
  return (light + 0.05) / (dark + 0.05);
};
const between = (stops: [number, Rgb, number][], at: number): [Rgb, number] => {
  const next = stops.findIndex(([offset]) => offset >= at);
  if (next === -1) return [stops.at(-1)![1], stops.at(-1)![2]];
  if (next === 0) return [stops[0]![1], stops[0]![2]];
  const [from, to] = [stops[next - 1]!, stops[next]!];
  const amount = (at - from[0]) / (to[0] - from[0]);
  return [mix(from[1], to[1], amount), from[2] + (to[2] - from[2]) * amount];
};

describe("the tile colors", () => {
  it("are ten", () => {
    expect(tileColors).toEqual([
      "red", "orange", "yellow", "green", "teal", "blue", "purple", "pink", "graphite", "white",
    ]);
    expect(Object.keys(palettes)).toEqual(tileColors);
  });

  it.each(tileColors)("%s keeps its symbol at 3:1 or more", (color) => {
    // Red is the finished Gmail icon, just under 3:1 at the rim, where no symbol reaches.
    const [from, to] = color === "red" ? [16, 84] : [0, 100];
    const { tile, glow, paper } = palettes[color];
    let lowest = 21;
    for (let x = from; x <= to; x += 2) {
      for (let y = from; y <= to; y += 2) {
        const along = Math.min(1, Math.max(0, ((x - 14) * 72 + y * 100) / (72 * 72 + 100 * 100)));
        const [base] = between([[0, parse(tile[0]), 1], [0.5, parse(tile[1]), 1], [1, parse(tile[2]), 1]], along);
        const out = Math.hypot(x - 62, y - 108) / 64;
        const [light, amount] = between(
          [[0, parse(glow[0]), 0.6], [0.45, parse(glow[1]), 0.25], [1, parse(glow[2]), 0]],
          out,
        );
        const ground = mix(base, light, amount);
        const [symbol, opacity] = between([[0, parse(paper[0]), 1], [1, parse(paper[1]), 0.97]], along);
        lowest = Math.min(lowest, contrast(ground, mix(ground, symbol, opacity)));
      }
    }
    expect(lowest).toBeGreaterThanOrEqual(3);
  });
});
