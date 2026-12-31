import { drawBitmap, loadImage, newCanvas, svgDataUrl } from "./canvas";
import { iconSizes, type IconSet } from "./grid";
import { readPicture } from "./picture";
import { asPictureError } from "./picture-error";
import { drawPicture } from "./picture-tile";
import { tileSvg, type IconSpec } from "./tile";

export type RenderedIcon = { pixels: number; png: Uint8Array };

const largestBitmap = 1024;

async function toPng(svg: string, pixels: number): Promise<Uint8Array> {
  const { canvas, context } = newCanvas(pixels, pixels);
  context.drawImage(await loadImage(svgDataUrl(svg)), 0, 0, pixels, pixels);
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
    const { canvas, size } = await drawBitmap(picture, largestBitmap);
    const bitmap = { ...size, dataUrl: canvas.toDataURL("image/png") };
    return drawSizes(set, (pixels) => drawPicture(bitmap, spec, set, pixels));
  });
}
