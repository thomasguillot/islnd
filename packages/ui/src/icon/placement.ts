import type { Placement } from "./glass";
import { isSmall, tileWidth } from "./grid";
import { capHeight as cap } from "./letters";
import type { Shape } from "./shape";
import { round } from "./tile-parts";

const clamp = (value: number, limit: number) => Math.min(limit, Math.max(-limit, value));

function snap(length: number, pixels: number): number {
  if (!isSmall(pixels)) return length;
  const pair = 200 / tileWidth(pixels);
  return Math.round((length * 1.06) / pair) * pair;
}

function placeAt(scale: number, x: number, y: number): Placement {
  return { x: round(50 - x * scale), y: round(50 - y * scale), scale: round(scale) };
}

function balance(edge: number, otherEdge: number, weight: number, scale: number, pixels: number): number {
  const middle = (edge + otherEdge) / 2;
  if (isSmall(pixels)) return middle;
  return middle + clamp((weight - middle) * 0.35, 3 / scale);
}

export function placeSymbol(shape: Shape, pixels: number): Placement {
  const width = shape.right - shape.left;
  const height = shape.bottom - shape.top;
  const long = Math.max(width, height);
  const solid = Math.min(1, shape.ink / (width * height));
  const boost = 1 + 0.16 * Math.max(0, 0.8 - solid);
  const size = Math.min(58, (47.5 * boost * long) / Math.sqrt(width * height));
  const scale = snap(size, pixels) / long;
  return placeAt(
    scale,
    balance(shape.left, shape.right, shape.x, scale, pixels),
    balance(shape.top, shape.bottom, shape.y, scale, pixels),
  );
}

export function placeLetter(shape: Shape, pixels: number): Placement {
  const width = shape.right - shape.left;
  const height = shape.bottom - shape.top;
  const size = Math.min(48, (58 * cap) / width, (58 * cap) / height);
  const scale = snap(size, pixels) / cap;
  const isAccented = height > cap * 1.2;
  const middle = isAccented ? (shape.top + shape.bottom) * 0.35 - cap * 0.15 : -cap / 2;
  return placeAt(scale, balance(shape.left, shape.right, shape.x, scale, pixels), middle);
}
