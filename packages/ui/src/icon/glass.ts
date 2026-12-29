import { isSmall, type IconSet } from "./grid";
import { palettes, type Palette, type TileColor } from "./palette";
import { blur, border, ground, round, stop, svgDocument, tileClip } from "./tile-parts";

export type Placement = { x: number; y: number; scale: number };
type Mark = { path: string; evenOdd?: boolean; at?: Placement };

function paperGradient(paper: Palette["paper"], at?: Placement): string {
  const across = (value: number) => round((value - (at?.x ?? 0)) / (at?.scale ?? 1));
  const down = (value: number) => round((value - (at?.y ?? 0)) / (at?.scale ?? 1));
  return `<linearGradient id="paper" gradientUnits="userSpaceOnUse" x1="${across(14)}" y1="${down(0)}" x2="${across(86)}" y2="${down(100)}">${stop(0, paper[0])}${stop(1, paper[1], 0.97)}</linearGradient>`;
}

export function drawGlass(mark: Mark, color: TileColor, set: IconSet, pixels: number): string {
  const palette = Object.hasOwn(palettes, color) ? palettes[color] : palettes.graphite;
  const small = isSmall(pixels);
  const base = ground(palette);
  const { defs, under, over } = border(palette, set, pixels);
  const move = mark.at ? `transform="translate(${mark.at.x} ${mark.at.y}) scale(${mark.at.scale})" ` : "";
  const symbol = (fill: string) =>
    `<path ${move}d="${mark.path}" fill="${fill}"${mark.evenOdd ? ' fill-rule="evenodd"' : ""}/>`;
  return svgDocument(
    pixels,
    [
      ...base.defs,
      ...defs,
      ...(small ? [] : [blur]),
      ...(small || set === "default" ? [] : [tileClip]),
      paperGradient(palette.paper, mark.at),
    ],
    [
      ...under,
      ...base.body,
      ...over,
      ...(small ? [] : [`<g filter="url(#blur)" opacity="0.42"><g transform="translate(0 2.4)">${symbol(palette.shade)}</g></g>`]),
      symbol("url(#paper)"),
    ],
  );
}
