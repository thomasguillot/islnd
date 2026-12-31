import { PictureError } from "./picture-error";
import { readRaster, type Size } from "./raster";

export type Picture = Size & { dataUrl: string };

// Enough for 1024 px of an icon, even as noise.
const largestFile = 6 * 1024 * 1024;
const longestRatio = 20;

function decode(body: string): Uint8Array {
  if (!/^[A-Za-z0-9+/]+={0,2}$/.test(body)) throw new PictureError("unreadable");
  let text: string;
  try {
    text = atob(body);
  } catch {
    throw new PictureError("unreadable");
  }
  const bytes = new Uint8Array(text.length);
  for (let at = 0; at < text.length; at += 1) bytes[at] = text.charCodeAt(at);
  return bytes;
}

export function readPicture(dataUrl: string): Picture {
  const [, body] = /^data:image\/(?:png|jpe?g|webp)(?:;[\w=.-]+)*;base64,([^]*)$/i.exec(dataUrl) ?? [];
  if (body === undefined) throw new PictureError("unsupported");
  if (body.length > (largestFile / 3) * 4) throw new PictureError("too-large");

  const raster = readRaster(decode(body));
  if (!raster) throw new PictureError("unsupported");
  const { type, width, height } = raster;
  const ratio = width / height;
  if (Math.max(ratio, 1 / ratio) > longestRatio) throw new PictureError("unsupported");
  return { dataUrl: `data:image/${type};base64,${body}`, width, height };
}

export function isSquare({ width, height }: Size): boolean {
  return Math.abs(Math.log(width / height)) < 0.03;
}
