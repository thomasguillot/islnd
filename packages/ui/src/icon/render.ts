import { isSquare, PictureError, readPicture, type Picture } from "./picture";
import { iconSizes, tileSvg, type IconSet, type IconSpec } from "./tile";

export type RenderedIcon = { pixels: number; png: Uint8Array };

export function svgDataUrl(svg: string): string {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

async function load(source: string): Promise<HTMLImageElement> {
  const image = new Image();
  image.src = source;
  await image.decode();
  return image;
}

async function loadPicture(picture: Picture): Promise<HTMLImageElement> {
  try {
    return await load(picture.dataUrl);
  } catch {
    throw new PictureError("unreadable");
  }
}

export async function fitPicture(dataUrl: string): Promise<"fill" | "inset"> {
  const picture = readPicture(dataUrl);
  const image = await loadPicture(picture);
  if (!isSquare(picture)) return "inset";
  const side = 64;
  const canvas = document.createElement("canvas");
  canvas.width = side;
  canvas.height = side;
  const context = canvas.getContext("2d")!;
  context.drawImage(image, 0, 0, side, side);
  const { data } = context.getImageData(0, 0, side, side);
  const clear = data.filter((value, at) => at % 4 === 3 && value < 128).length;
  return clear / (side * side) < 0.1 ? "fill" : "inset";
}

async function toPng(svg: string, pixels: number): Promise<Uint8Array> {
  const canvas = document.createElement("canvas");
  canvas.width = pixels;
  canvas.height = pixels;
  canvas.getContext("2d")!.drawImage(await load(svgDataUrl(svg)), 0, 0, pixels, pixels);
  const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
  if (!blob) throw new Error(`The ${pixels} px icon could not be drawn.`);
  return new Uint8Array(await blob.arrayBuffer());
}

export async function renderIcon(spec: IconSpec, set: IconSet): Promise<RenderedIcon[]> {
  if (spec.kind === "picture") {
    await loadPicture(readPicture(spec.dataUrl));
  }
  const icons: RenderedIcon[] = [];
  for (const pixels of iconSizes(set)) {
    icons.push({ pixels, png: await toPng(tileSvg(spec, set, pixels), pixels) });
  }
  return icons;
}
