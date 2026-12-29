import { isSmall, tileWidth, type IconSet } from "./grid";
import type { Palette } from "./palette";

export const round = (value: number) => Number(value.toFixed(4));

export const diagonal = 'gradientUnits="userSpaceOnUse" x1="14" y1="0" x2="86" y2="100"';
const tileShape = '<rect width="100" height="100" rx="22.5"';
export const tileClip = `<clipPath id="shape">${tileShape}/></clipPath>`;
export const blur =
  '<filter id="blur" filterUnits="userSpaceOnUse" x="-12" y="-12" width="124" height="124"><feGaussianBlur stdDeviation="1.7"/></filter>';

export function stop(offset: number, color: string, opacity = 1): string {
  return `<stop offset="${offset}" stop-color="${color}"${opacity === 1 ? "" : ` stop-opacity="${opacity}"`}/>`;
}

export function svgDocument(pixels: number, defs: string[], body: string[]): string {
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

export function ground({ tile, glow }: Palette) {
  return {
    defs: [
      `<linearGradient id="tile" ${diagonal}>${stop(0, tile[0])}${stop(0.5, tile[1])}${stop(1, tile[2])}</linearGradient>`,
      `<radialGradient id="glow" gradientUnits="userSpaceOnUse" cx="62" cy="108" r="64">${stop(0, glow[0], 0.6)}${stop(0.45, glow[1], 0.25)}${stop(1, glow[2], 0)}</radialGradient>`,
    ],
    body: [`${tileShape} fill="url(#tile)"/>`, `${tileShape} fill="url(#glow)"/>`],
  };
}

export function border({ rim, shade, line, outline: wide }: Palette, set: IconSet, pixels: number) {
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
