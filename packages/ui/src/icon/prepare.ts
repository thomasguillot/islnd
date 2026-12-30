import { drawBitmap, newCanvas, shrink } from "./canvas";
import { tileWidth } from "./grid";
import { findOwnTile } from "./own-tile";
import { isSquare, readPicture } from "./picture";
import { asPictureError } from "./picture-error";
import type { PictureLook } from "./picture-tile";

export type PreparedPicture = {
  dataUrl: string;
  /** False when filling the tile would cut the picture off, or hide it against the ground. */
  canFill: boolean;
} & Required<PictureLook>;

// No icon shows a picture larger than this.
const longestSide = tileWidth(1024);
// In an icon of this size, its own tile has as many pixels as ours.
const longestSource = 1024;
const lookSample = 64;
const tileSample = 256;

function sample(source: HTMLCanvasElement, side: number): ImageData {
  const scale = Math.min(1, side / Math.max(source.width, source.height));
  const width = Math.max(1, Math.round(source.width * scale));
  const height = Math.max(1, Math.round(source.height * scale));
  const { context } = newCanvas(width, height);
  context.imageSmoothingQuality = "high";
  context.drawImage(source, 0, 0, width, height);
  return context.getImageData(0, 0, width, height);
}

// A tile within ours would look wrong, so one the picture brings along takes the place of ours.
function crop(source: HTMLCanvasElement): HTMLCanvasElement {
  const { data, width: columns } = sample(source, tileSample);
  const { x, y, ...part } = findOwnTile(data, columns) ?? { x: 0, y: 0, width: 1, height: 1 };
  const from = { width: part.width * source.width, height: part.height * source.height };
  const to = shrink({ width: Math.round(from.width), height: Math.round(from.height) }, longestSide);
  if (to.width === source.width && to.height === source.height) return source;
  const { canvas, context } = newCanvas(to.width, to.height);
  context.imageSmoothingQuality = "high";
  context.drawImage(source, x * source.width, y * source.height, from.width, from.height, 0, 0, to.width, to.height);
  return canvas;
}

function chooseLook(canvas: HTMLCanvasElement): Omit<PreparedPicture, "dataUrl"> {
  const { data } = sample(canvas, lookSample);
  const linear = (value: number) => (value / 255) ** 2.2;
  let clear = 0;
  let light = 0;
  for (let at = 0; at < data.length; at += 4) {
    const [red, green, blue, alpha] = data.subarray(at, at + 4) as unknown as [number, number, number, number];
    if (alpha < 128) clear += 1;
    else if (0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue) > 0.75) light += 1;
  }
  const all = data.length / 4;
  const isLogo = clear / all >= 0.1;
  const tile = isLogo && light > (all - clear) * 0.6 ? "graphite" : "white";
  return {
    fit: isSquare(canvas) && !isLogo ? "fill" : "inset",
    tile,
    canFill: isSquare(canvas) && tile === "white",
  };
}

/** Turns a picture into an upright PNG that `tileSvg` and `renderIcon` accept, and says how to show it. */
export async function preparePicture(dataUrl: string): Promise<PreparedPicture> {
  return asPictureError(async () => {
    const canvas = crop((await drawBitmap(readPicture(dataUrl), longestSource)).canvas);
    return { dataUrl: readPicture(canvas.toDataURL("image/png")).dataUrl, ...chooseLook(canvas) };
  });
}
