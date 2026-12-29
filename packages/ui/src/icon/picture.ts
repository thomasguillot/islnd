export type PictureErrorCode = "unsupported" | "unreadable" | "too-large";

export class PictureError extends Error {
  override name = "PictureError";

  constructor(readonly code: PictureErrorCode) {
    super(`The picture is ${code}.`);
  }
}

export type Picture = { dataUrl: string; width: number; height: number };

const largestFile = 3 * 1024 * 1024;
const largestSide = 8192;

function toBytes(encoded: string): Uint8Array {
  const text = atob(encoded);
  return Uint8Array.from(text, (letter) => letter.charCodeAt(0));
}

function toBase64(bytes: Uint8Array): string {
  let text = "";
  for (let at = 0; at < bytes.length; at += 8192) {
    text += String.fromCharCode(...bytes.subarray(at, at + 8192));
  }
  return btoa(text);
}

type Size = { width: number; height: number };

const startsWith = (bytes: Uint8Array, text: string, at = 0) =>
  [...text].every((letter, index) => bytes[at + index] === letter.charCodeAt(0));

function pngSize(bytes: Uint8Array, view: DataView): Size | undefined {
  let at = 8;
  while (at + 12 <= bytes.length) {
    if (startsWith(bytes, "IEND", at + 4)) {
      return { width: view.getUint32(16), height: view.getUint32(20) };
    }
    at += 12 + view.getUint32(at);
  }
  return undefined;
}

function jpegSize(view: DataView): Size | undefined {
  let at = 2;
  while (at + 9 <= view.byteLength) {
    if (view.getUint8(at) !== 0xff) return undefined;
    const marker = view.getUint8(at + 1);
    if (marker === 0xff) {
      at += 1;
      continue;
    }
    if (marker >= 0xc0 && marker <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(marker)) {
      return { width: view.getUint16(at + 7), height: view.getUint16(at + 5) };
    }
    at += 2 + view.getUint16(at + 2);
  }
  return undefined;
}

function webpSize(bytes: Uint8Array, view: DataView): Size | undefined {
  if (bytes.length < 25 || view.getUint32(4, true) + 8 > bytes.length) return undefined;
  if (startsWith(bytes, "VP8L", 12)) {
    const packed = view.getUint32(21, true);
    return { width: (packed & 0x3fff) + 1, height: ((packed >>> 14) & 0x3fff) + 1 };
  }
  if (bytes.length < 30) return undefined;
  if (startsWith(bytes, "VP8 ", 12)) {
    return { width: view.getUint16(26, true) & 0x3fff, height: view.getUint16(28, true) & 0x3fff };
  }
  if (startsWith(bytes, "VP8X", 12)) {
    const side = (at: number) => (view.getUint16(at, true) | (view.getUint8(at + 2) << 16)) + 1;
    return { width: side(24), height: side(27) };
  }
  return undefined;
}

function svgSize(bytes: Uint8Array): Size | undefined {
  const markup = new TextDecoder().decode(bytes).replace(/<!--[^]*?-->/g, "");
  const root = /<(?:\w+:)?svg(?=[\s/>])(?:"[^"]*"|'[^']*'|[^"'>])*>/.exec(markup)?.[0];
  if (!root) return undefined;
  const attribute = (name: string) => new RegExp(`\\s${name}\\s*=\\s*["']([^"']*)["']`).exec(root)?.[1] ?? "";
  const length = (name: string) => Number(/^\s*(\d*\.?\d+)(?:px)?\s*$/.exec(attribute(name))?.[1]);
  const box = attribute("viewBox").trim().split(/[\s,]+/).map(Number);
  const sizes = [
    { width: length("width"), height: length("height") },
    { width: box[2] ?? 0, height: box[3] ?? 0 },
  ];
  return sizes.find(({ width, height }) => width > 0 && height > 0) ?? { width: 1, height: 1 };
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

  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let type = "";
  let size: Size | undefined;
  if (startsWith(bytes, "\x89PNG\r\n\x1a\n")) {
    type = "png";
    size = pngSize(bytes, view);
  } else if (startsWith(bytes, "\xff\xd8")) {
    type = "jpeg";
    size = jpegSize(view);
  } else if (startsWith(bytes, "RIFF") && startsWith(bytes, "WEBP", 8)) {
    type = "webp";
    size = webpSize(bytes, view);
  } else if (/^svg/i.test(label)) {
    type = "svg+xml";
    size = svgSize(bytes);
  }
  if (!size || size.width === 0 || size.height === 0) throw new PictureError("unreadable");
  if (type !== "svg+xml" && Math.max(size.width, size.height) > largestSide) throw new PictureError("too-large");
  return { dataUrl: `data:image/${type};base64,${encoded}`, ...size };
}

export function isSquare({ width, height }: Size): boolean {
  return Math.abs(Math.log(width / height)) < 0.03;
}
