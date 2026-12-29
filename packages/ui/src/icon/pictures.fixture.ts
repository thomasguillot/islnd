const url = (type: string, bytes: number[], length = bytes.length) => {
  const all = Buffer.alloc(Math.max(length, bytes.length));
  all.set(bytes);
  return `data:image/${type};base64,${all.toString("base64")}`;
};
const text = (value: string) => [...value].map((letter) => letter.charCodeAt(0));
const big = (value: number, bytes: number) => Array.from({ length: bytes }, (_, at) => (value >>> (8 * (bytes - 1 - at))) & 255);
const little = (value: number, bytes: number) => big(value, bytes).reverse();

export const png = (width: number, height: number, length?: number) =>
  url("png", [137, 80, 78, 71, 13, 10, 26, 10, ...big(13, 4), ...text("IHDR"), ...big(width, 4), ...big(height, 4), 8, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, ...text("IEND"), 0, 0, 0, 0], length);

export const jpeg = (width: number, height: number) =>
  url("jpeg", [255, 216, 255, 224, 0, 4, 0, 0, 255, 194, 0, 11, 8, ...big(height, 2), ...big(width, 2), 1, 1, 17, 0]);

export const webp = (kind: "VP8 " | "VP8L" | "VP8X", width: number, height: number) => {
  const body = {
    "VP8 ": [0, 0, 0, 157, 1, 42, ...little(width, 2), ...little(height, 2)],
    VP8L: [47, ...little((width - 1) | ((height - 1) << 14), 4)],
    VP8X: [16, 0, 0, 0, ...little(width - 1, 3), ...little(height - 1, 3)],
  }[kind];
  return url("webp", [...text("RIFF"), ...little(body.length + 16, 4), ...text("WEBP"), ...text(kind), ...little(body.length, 4), ...body, 0, 0, 0, 0]);
};

export const svgUrl = (markup: string) => `data:image/svg+xml;base64,${Buffer.from(markup).toString("base64")}`;

export const bytesUrl = (type: string, bytes: Uint8Array) =>
  `data:image/${type};base64,${Buffer.from(bytes).toString("base64")}`;

export const toBytes = (dataUrl: string) => new Uint8Array(Buffer.from(dataUrl.split(",")[1]!, "base64"));
