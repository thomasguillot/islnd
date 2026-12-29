import { isSquare, readPicture, type Picture } from "./picture";
import { PictureError } from "./picture-error";
import { drawPicture, iconSizes, tileSvg, type IconSet, type IconSpec, type PictureLook } from "./tile";

export type RenderedIcon = { pixels: number; png: Uint8Array };

const largestBitmap = 1024;
const sampleSide = 64;

export function svgDataUrl(svg: string): string {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

async function load(source: string): Promise<HTMLImageElement> {
  const image = new Image();
  image.src = source;
  await image.decode();
  return image;
}

function newCanvas(width: number, height: number) {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("The canvas could not be used.");
  return { canvas, context };
}

async function asPictureError<Result>(work: () => Promise<Result>): Promise<Result> {
  try {
    return await work();
  } catch (error) {
    throw error instanceof PictureError ? error : new PictureError("unreadable");
  }
}

async function drawBitmap(picture: Picture, longest: number) {
  await load(picture.dataUrl);
  const isDrawing = picture.dataUrl.startsWith("data:image/svg+xml");
  const long = Math.max(picture.width, picture.height);
  const scale = (isDrawing ? longest : Math.min(longest, long)) / long;
  const width = Math.max(1, Math.round(picture.width * scale));
  const height = Math.max(1, Math.round(picture.height * scale));
  // WebKit gives an SVG without a size of its own a 300 x 150 box, so it is drawn inside one that has.
  const frame = `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}"><image width="${width}" height="${height}" href="${picture.dataUrl}"/></svg>`;
  const { canvas, context } = newCanvas(width, height);
  context.drawImage(await load(svgDataUrl(frame)), 0, 0, width, height);
  return { canvas, context };
}

export async function inspectPicture(dataUrl: string): Promise<Required<PictureLook>> {
  return asPictureError(async () => {
    const picture = readPicture(dataUrl);
    const { canvas, context } = await drawBitmap(picture, sampleSide);
    const { data } = context.getImageData(0, 0, canvas.width, canvas.height);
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
    return {
      fit: isSquare(picture) && !isLogo ? "fill" : "inset",
      tile: isLogo && light > (all - clear) * 0.6 ? "graphite" : "white",
    };
  });
}

async function toPng(svg: string, pixels: number): Promise<Uint8Array> {
  const { canvas, context } = newCanvas(pixels, pixels);
  context.drawImage(await load(svgDataUrl(svg)), 0, 0, pixels, pixels);
  const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
  if (!blob) throw new Error(`The ${pixels} px icon could not be drawn.`);
  return new Uint8Array(await blob.arrayBuffer());
}

async function drawSizes(set: IconSet, draw: (pixels: number) => string): Promise<RenderedIcon[]> {
  const icons: RenderedIcon[] = [];
  for (const pixels of iconSizes(set)) {
    icons.push({ pixels, png: await toPng(draw(pixels), pixels) });
  }
  return icons;
}

export async function renderIcon(spec: IconSpec, set: IconSet): Promise<RenderedIcon[]> {
  if (spec.kind !== "picture") {
    return drawSizes(set, (pixels) => tileSvg(spec, set, pixels));
  }
  return asPictureError(async () => {
    const picture = readPicture(spec.dataUrl);
    const { canvas } = await drawBitmap(picture, largestBitmap);
    const bitmap = { ...picture, dataUrl: canvas.toDataURL("image/png") };
    return drawSizes(set, (pixels) => drawPicture(bitmap, spec, set, pixels));
  });
}
