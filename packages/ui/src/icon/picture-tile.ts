import { isSmall, type IconSet } from "./grid";
import { palettes, type Palette } from "./palette";
import { isSquare, type Picture } from "./picture";
import { blur, border, diagonal, ground, round, stop, svgDocument, tileClip } from "./tile-parts";

export type PictureLook = { fit?: "fill" | "inset"; tile?: "white" | "graphite" };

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
