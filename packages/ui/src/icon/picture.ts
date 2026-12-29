import { PictureError } from "./picture-error";
import { readRaster, toBytes, type Size } from "./raster";
import { inspectSvg } from "./svg";

export type Picture = Size & { dataUrl: string };

const largestFile = 3 * 1024 * 1024;
const largestSvg = 1024 * 1024;
const longestRatio = 20;

function toBase64(bytes: Uint8Array): string {
  let text = "";
  for (let at = 0; at < bytes.length; at += 8192) {
    text += String.fromCharCode(...bytes.subarray(at, at + 8192));
  }
  return btoa(text);
}

export function readPicture(dataUrl: string): Picture {
  const [, label, options, body] = /^data:image\/(png|jpe?g|webp|svg\+xml)((?:;[\w=.-]+)*),([^]*)$/i.exec(dataUrl) ?? [];
  if (label === undefined || body === undefined) throw new PictureError("unsupported");
  if (body.length > largestFile * 3) throw new PictureError("too-large");

  let bytes: Uint8Array;
  let encoded = body;
  try {
    if (/;base64$/i.test(options ?? "")) {
      if (!/^[A-Za-z0-9+/]+={0,2}$/.test(body)) throw new PictureError("unreadable");
      bytes = toBytes(body);
    } else {
      bytes = new TextEncoder().encode(decodeURIComponent(body));
      encoded = toBase64(bytes);
    }
  } catch {
    throw new PictureError("unreadable");
  }
  if (bytes.length > largestFile) throw new PictureError("too-large");

  const raster = readRaster(bytes);
  const isDrawing = !raster && /^svg/i.test(label);
  if (!raster && !isDrawing) throw new PictureError("unreadable");
  if (isDrawing && bytes.length > largestSvg) throw new PictureError("too-large");
  const { width, height } = raster ?? inspectSvg(new TextDecoder().decode(bytes));
  const ratio = width / height;
  if (Math.max(ratio, 1 / ratio) > longestRatio) throw new PictureError("unsupported");
  return { dataUrl: `data:image/${raster?.type ?? "svg+xml"};base64,${encoded}`, width, height };
}

export function isSquare({ width, height }: Size): boolean {
  return Math.abs(Math.log(width / height)) < 0.03;
}
