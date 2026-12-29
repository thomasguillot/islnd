import type { Picture } from "./picture";

export function svgDataUrl(svg: string): string {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

export async function loadImage(source: string): Promise<HTMLImageElement> {
  const image = new Image();
  image.src = source;
  await image.decode();
  return image;
}

export function newCanvas(width: number, height: number) {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("The canvas could not be used.");
  return { canvas, context };
}

// Drawing the decoded image itself gives the first frame of an animated file.
export async function drawBitmap(picture: Picture, longest: number) {
  const image = await loadImage(picture.dataUrl);
  // The decoder's size has a photo's EXIF rotation applied, which the size in its header does not.
  const size = { width: image.naturalWidth, height: image.naturalHeight };
  const side = Math.max(size.width, size.height);
  // Rounded up, so that a long picture never gets longer than readPicture accepts.
  const fit = (length: number) => (side > longest ? Math.ceil((length * longest) / side) : length);
  const width = fit(size.width);
  const height = fit(size.height);
  const { canvas, context } = newCanvas(width, height);
  context.imageSmoothingQuality = "high";
  context.drawImage(image, 0, 0, width, height);
  return { canvas, context, size };
}
