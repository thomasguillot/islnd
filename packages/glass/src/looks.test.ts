import { readFileSync } from "node:fs";
import { describe, expect, test } from "vitest";
import { apca, fade, toRgb } from "../../ui/src/contrast.fixture";
import { palettes } from "../../ui/src/icon/palette";
import { CARD, FROSTED } from "./kit.js";
import { looks } from "./looks";

type Rgb = ReturnType<typeof toRgb>;
type Theme = "light" | "dark";

const css = readFileSync(new URL("../../ui/tokens.css", import.meta.url), "utf8");
const [light = "", dark = ""] = css.split("@media (prefers-color-scheme: dark)");
const colorsIn = (block: string) =>
  Object.fromEntries([...block.matchAll(/--([\w-]+):\s*(#[\da-f]{3,6});/gi)].map(([, name, value]) => [name!, value!]));
const tokens = { light: colorsIn(light), dark: { ...colorsIn(light), ...colorsIn(dark) } };
const faded = Number(/--faded: ([\d.]+);/.exec(css)![1]);

const luma = ([red, green, blue]: Rgb) => 0.2126 * red + 0.7152 * green + 0.0722 * blue;
const each = (color: Rgb, change: (value: number) => number) =>
  color.map((value) => Math.min(255, Math.max(0, change(value)))) as Rgb;

/** What a sheet makes of a color behind it: the kit saturates it, then covers it. */
function sheetOver(behind: Rgb, theme: Theme): Rgb {
  const vivid = each(behind, (value) => luma(behind) + (value - luma(behind)) * CARD.saturation);
  return fade(toRgb(looks[theme].pane), vivid, looks[theme].cover);
}

/** What a button or a field makes of the sheet it is on, from the kit's shader. */
function controlOn(sheet: Rgb, theme: Theme): Rgb {
  const { lift, gain, curve, saturation } = FROSTED[theme];
  const light = luma(sheet) / 255;
  return each(sheet, (value) => 255 * (lift + light * (gain - curve * light)) + (value - luma(sheet)) * saturation);
}

const icons = Object.entries(palettes).flatMap(([name, { tile, glow }]) => [...tile, ...glow].map((color) => [name, color] as const));

/** With the lowest APCA contrast (Lc) each may have, whatever is behind the sheet. */
const onSheet = { ink: 75, sub: 60, "glass-bad": 75, "glass-edge": 45, accent: 45 };
const onControl = { ink: 75, sub: 60, "glass-bad": 75, "glass-edge": 45, accent: 45 };

describe.each(["light", "dark"] as const)("%s", (theme) => {
  const page = tokens[theme].bg!;
  // Pictures of one's own can hold any color.
  const extremes = ["#000000", "#ffffff", "#ffff00", "#0000ff", "#ff0000", "#00ff00"].map((color) => [color, color] as const);
  const behind = [["the page", page] as const, ...icons, ...extremes];

  test.each(Object.entries(onSheet))("%s reads on a sheet over any icon, at Lc %i", (name, least) => {
    for (const [icon, color] of behind) {
      expect(apca(toRgb(tokens[theme][name]!), sheetOver(toRgb(color), theme)), icon).toBeGreaterThanOrEqual(least);
    }
  });

  test.each(Object.entries(onControl))("%s reads on a control on that sheet, at Lc %i", (name, least) => {
    for (const [icon, color] of behind) {
      const ground = controlOn(sheetOver(toRgb(color), theme), theme);
      expect(apca(toRgb(tokens[theme][name]!), ground), icon).toBeGreaterThanOrEqual(least);
    }
  });

  test("the plain switch has the colors of the drawn one", () => {
    const { track, accent } = looks[theme].controls;
    expect([tokens[theme]["glass-off"], tokens[theme]["glass-on"]]).toEqual([track, accent]);
  });

  test("a switch is seen, on, off and not usable yet", () => {
    const { track, accent } = looks[theme].controls;
    const knob = toRgb("#ffffff");
    expect(apca(knob, toRgb(accent))).toBeGreaterThanOrEqual(45);
    expect(apca(knob, toRgb(track))).toBeGreaterThanOrEqual(45);
    for (const [icon, color] of behind) {
      const sheet = sheetOver(toRgb(color), theme);
      expect(apca(toRgb(accent), sheet), icon).toBeGreaterThanOrEqual(45);
      expect(apca(fade(toRgb(tokens[theme].sub!), sheet, faded), sheet), icon).toBeGreaterThanOrEqual(30);
    }
  });

  test("a sheet nothing shines through is made of a color the tokens are checked on, or close to it", () => {
    for (const [name, least] of Object.entries(onSheet)) {
      expect(apca(toRgb(tokens[theme][name]!), toRgb(looks[theme].pane))).toBeGreaterThanOrEqual(least);
    }
  });
});
