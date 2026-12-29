import letters from "../../data/letters.json";
import { palettes, type Palette, type TileColor } from "./palette";
import { findSymbol } from "./phosphor";
import { isSquare, readPicture, type Picture } from "./picture";
import { measure, type Shape } from "./shape";

export type IconSet = "default" | "classic";

export type IconSpec =
  | { kind: "symbol"; name: string; color: TileColor }
  | { kind: "letter"; letter: string; color: TileColor }
  | ({ kind: "picture"; dataUrl: string } & PictureLook);

export type PictureLook = { fit?: "fill" | "inset"; tile?: "white" | "graphite" };

type Placement = { x: number; y: number; scale: number };
type Mark = { path: string; evenOdd?: boolean; at?: Placement };

const tileWidths: Record<number, number> = { 16: 14, 32: 28, 64: 52, 128: 104, 256: 206, 512: 412, 1024: 824 };
const outlines: Record<string, string> = letters.outlines;

export function iconSizes(set: IconSet): number[] {
  return Object.keys(tileWidths)
    .map(Number)
    .filter((pixels) => set === "classic" || pixels > 16);
}

const tileWidth = (pixels: number) => tileWidths[pixels] ?? (pixels * 824) / 1024;
const isSmall = (pixels: number) => pixels <= 32;
const round = (value: number) => Number(value.toFixed(4));
const clamp = (value: number, limit: number) => Math.min(limit, Math.max(-limit, value));

const diagonal = 'gradientUnits="userSpaceOnUse" x1="14" y1="0" x2="86" y2="100"';
const tileShape = '<rect width="100" height="100" rx="22.5"';
const tileClip = `<clipPath id="shape">${tileShape}/></clipPath>`;
const blur =
  '<filter id="blur" filterUnits="userSpaceOnUse" x="-12" y="-12" width="124" height="124"><feGaussianBlur stdDeviation="1.7"/></filter>';

function stop(offset: number, color: string, opacity = 1): string {
  return `<stop offset="${offset}" stop-color="${color}"${opacity === 1 ? "" : ` stop-opacity="${opacity}"`}/>`;
}

function svgDocument(pixels: number, defs: string[], body: string[]): string {
  const side = round((pixels * 100) / tileWidth(pixels));
  const start = round((100 - side) / 2);
  return [
    `<svg xmlns="http://www.w3.org/2000/svg" width="${pixels}" height="${pixels}" viewBox="${start} ${start} ${side} ${side}">`,
    "<defs>",
    ...defs,
    "</defs>",
    ...body,
    "</svg>",
  ].join("\n");
}

function ground({ tile, glow }: Palette) {
  return {
    defs: [
      `<linearGradient id="tile" ${diagonal}>${stop(0, tile[0])}${stop(0.5, tile[1])}${stop(1, tile[2])}</linearGradient>`,
      `<radialGradient id="glow" gradientUnits="userSpaceOnUse" cx="62" cy="108" r="64">${stop(0, glow[0], 0.6)}${stop(0.45, glow[1], 0.25)}${stop(1, glow[2], 0)}</radialGradient>`,
    ],
    body: [`${tileShape} fill="url(#tile)"/>`, `${tileShape} fill="url(#glow)"/>`],
  };
}

function border({ rim, shade, line, outline: wide }: Palette, set: IconSet, pixels: number) {
  if (set === "default") return { defs: [], under: [], over: [] };
  const rimLight = `<linearGradient id="rim" ${diagonal}>${stop(0, rim[0])}${stop(0.28, rim[1], 0.55)}${stop(0.55, rim[1], 0.1)}${stop(0.8, rim[1], 0.2)}${stop(1, rim[2], 0.6)}</linearGradient>`;
  const width = wide?.[isSmall(pixels) ? "small" : "large"] ?? 0.4;
  const outline = `<rect x="${width / 2}" y="${width / 2}" width="${100 - width}" height="${100 - width}" rx="${22.5 - width / 2}" fill="none" stroke="${line}" stroke-opacity="0.3" stroke-width="${width}"/>`;
  if (isSmall(pixels)) {
    return {
      defs: [rimLight],
      under: [],
      over: ['<rect x="1.3" y="1.3" width="97.4" height="97.4" rx="21.2" fill="none" stroke="url(#rim)" stroke-width="2.6"/>', outline],
    };
  }
  return {
    defs: [
      rimLight,
      `<linearGradient id="edge" ${diagonal}>${stop(0, "#ffffff", 0.28)}${stop(0.4, "#ffffff", 0)}${stop(0.55, shade, 0)}${stop(1, shade, 0.5)}</linearGradient>`,
    ],
    under: [`<rect x="5" y="7" width="90" height="92" rx="21" fill="${line}" opacity="0.2" filter="url(#blur)"/>`],
    over: [
      `<g clip-path="url(#shape)">${tileShape} fill="none" stroke="url(#edge)" stroke-width="6" filter="url(#blur)"/></g>`,
      '<rect x="0.5" y="0.5" width="99" height="99" rx="22" fill="none" stroke="url(#rim)"/>',
      outline,
    ],
  };
}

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

function snap(length: number, pixels: number): number {
  if (!isSmall(pixels)) return length;
  const pair = 200 / tileWidth(pixels);
  return Math.round((length * 1.06) / pair) * pair;
}

function placeAt(scale: number, x: number, y: number): Placement {
  return { x: round(50 - x * scale), y: round(50 - y * scale), scale: round(scale) };
}

function balance(edge: number, otherEdge: number, weight: number, scale: number, pixels: number): number {
  const middle = (edge + otherEdge) / 2;
  if (isSmall(pixels)) return middle;
  return middle + clamp((weight - middle) * 0.35, 3 / scale);
}

function placeSymbol(shape: Shape, pixels: number): Placement {
  const width = shape.right - shape.left;
  const height = shape.bottom - shape.top;
  const long = Math.max(width, height);
  const solid = Math.min(1, shape.ink / (width * height));
  const boost = 1 + 0.16 * Math.max(0, 0.8 - solid);
  const size = Math.min(58, (47.5 * boost * long) / Math.sqrt(width * height));
  const scale = snap(size, pixels) / long;
  return placeAt(
    scale,
    balance(shape.left, shape.right, shape.x, scale, pixels),
    balance(shape.top, shape.bottom, shape.y, scale, pixels),
  );
}

function placeLetter(shape: Shape, pixels: number): Placement {
  const cap = letters.capHeight;
  const width = shape.right - shape.left;
  const height = shape.bottom - shape.top;
  const size = Math.min(48, (58 * cap) / width, (58 * cap) / height);
  const scale = snap(size, pixels) / cap;
  const isAccented = height > cap * 1.2;
  const middle = isAccented ? (shape.top + shape.bottom) * 0.35 - cap * 0.15 : -cap / 2;
  return placeAt(
    scale,
    balance(shape.left, shape.right, shape.x, scale, pixels),
    middle,
  );
}

function outlineOf(letter: string): string | undefined {
  const [first = ""] = letter.trim().normalize("NFC").toUpperCase();
  return Object.hasOwn(outlines, first) ? outlines[first] : undefined;
}

const pictureGlass: Palette = { ...palettes.white, shade: "#1c1d22" };

export function drawPicture(picture: Picture, { fit, tile }: PictureLook, set: IconSet, pixels: number): string {
  const ratio = picture.width / picture.height;
  const fills = fit === "fill" || (fit !== "inset" && isSquare(picture));
  const glass = tile === "graphite" ? palettes.graphite : palettes.white;
  const base = ground(glass);
  const { defs, under, over } = border(fills ? pictureGlass : glass, set, pixels);
  const reach = Math.min(60, 74 / Math.sqrt(Math.max(ratio, 1 / ratio)));
  const width = round(reach * Math.sqrt(ratio));
  const height = round(reach / Math.sqrt(ratio));
  const place = fills
    ? 'x="0" y="0" width="100" height="100" preserveAspectRatio="xMidYMid slice"'
    : `x="${round((100 - width) / 2)}" y="${round((100 - height) / 2)}" width="${width}" height="${height}" preserveAspectRatio="xMidYMid meet"`;
  const hasEdge = set === "classic" && !isSmall(pixels);
  const image = `<image ${place} href="${picture.dataUrl}"/>`;
  const sheen = `<linearGradient id="sheen" ${diagonal}>${stop(0, "#ffffff", 0.14)}${stop(0.5, "#ffffff", 0)}${stop(0.5, "#000000", 0)}${stop(1, "#000000", 0.06)}</linearGradient>`;
  return svgDocument(
    pixels,
    [
      ...(fills ? [sheen] : base.defs),
      ...defs,
      ...(hasEdge ? [blur] : []),
      ...(hasEdge || fills ? [tileClip] : []),
    ],
    [
      ...under,
      ...(fills
        ? [`<g clip-path="url(#shape)"><rect x="0.6" y="0.6" width="98.8" height="98.8" rx="21.9" fill="#ffffff"/>${image}<rect width="100" height="100" fill="url(#sheen)"/></g>`]
        : [...base.body, image]),
      ...over,
    ],
  );
}

export function tileSvg(spec: IconSpec, set: IconSet, pixels: number): string {
  if (spec.kind === "picture") {
    return drawPicture(readPicture(spec.dataUrl), spec, set, pixels);
  }
  const letter = spec.kind === "letter" ? outlineOf(spec.letter) : undefined;
  if (letter) {
    return drawGlass({ path: letter, at: placeLetter(measure(letter), pixels) }, spec.color, set, pixels);
  }
  const { path } = (spec.kind === "symbol" && findSymbol(spec.name)) || findSymbol("globe")!;
  return drawGlass({ path, at: placeSymbol(measure(path), pixels) }, spec.color, set, pixels);
}
