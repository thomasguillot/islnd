import { isSquare } from "./picture";

export type Box = { x: number; y: number; width: number; height: number };
/** `isWhole` is false when something of the picture lies beyond the tile. */
export type OwnTile = Box & { isWhole: boolean };

const solid = 230;
// Leaves room for a tool or a badge that lies across the edge.
const mostOutside = 0.15;
const tileShare = { least: 0.6, most: 0.97 };
// Takes the rim with it, and what shows where the corners aren't quite the same.
const trim = 0.012;
// Rounder corners are covered by cutting further in. Past this, too much of the drawing would go.
const mostTrim = 0.05;
const ourCorner = 21.9 / 98.8;
// Where our tile would show through, as a part of it. Only a few specks don't matter.
const mostClear = 0.0003;
// What may lie beyond the tile without being missed, as a part of it.
const mostLost = 0.005;

function span(counts: number[], part = 0.4): [start: number, length: number] {
  const least = Math.max(...counts) * part;
  const isLong = (count: number) => count > 0 && count >= least;
  const start = counts.findIndex(isLong);
  return [start, counts.findLastIndex(isLong) + 1 - start];
}

/**
 * Finds the tile of a picture that already is an icon: a solid rounded square with clear space, and
 * maybe a shadow, around it. Takes RGBA pixels and gives parts of the whole.
 */
export function findOwnTile(data: Uint8ClampedArray, columns: number): OwnTile | undefined {
  const rows = data.length / 4 / columns;
  const across = new Array<number>(rows).fill(0);
  const down = new Array<number>(columns).fill(0);
  const alpha = (column: number, row: number) => data[(row * columns + column) * 4 + 3]!;
  for (let row = 0; row < rows; row += 1) {
    for (let column = 0; column < columns; column += 1) {
      if (alpha(column, row) < solid) continue;
      across[row]! += 1;
      down[column]! += 1;
    }
  }
  const [top, height] = span(across);
  const [left, width] = span(down);
  const share = Math.max(width / columns, height / rows);
  const isTileSized =
    isSquare({ width: columns, height: rows }) &&
    isSquare({ width, height }) &&
    share >= tileShare.least &&
    share <= tileShare.most;
  if (!isTileSized) return undefined;

  const area = width * height;
  const usual = 1 - 2 * trim;
  // Cutting further in scales our shape about the tile's middle, so one pass can tell the scale at
  // which each point falls outside it.
  const [halfWidth, halfHeight] = [width / 2, height / 2];
  const radius = ourCorner * width;
  const [innerWidth, innerHeight] = [halfWidth - radius, halfHeight - radius];
  const square = innerWidth ** 2 + innerHeight ** 2 - radius ** 2;
  const reach = (x: number, y: number) => {
    const side = Math.max(x / halfWidth, y / halfHeight);
    if (x <= innerWidth * side || y <= innerHeight * side) return side;
    const along = innerWidth * x + innerHeight * y;
    return (along - Math.sqrt(Math.max(0, along ** 2 - square * (x ** 2 + y ** 2)))) / square;
  };
  const clear: number[] = [];
  let lost = 0;
  for (let row = 0; row < rows; row += 1) {
    for (let column = 0; column < columns; column += 1) {
      // The edge itself is never quite straight, so a pixel of it doesn't count as beyond.
      const isOutside = column < left - 1 || column > left + width || row < top - 1 || row > top + height;
      if (isOutside) {
        if (alpha(column, row) >= solid) lost += 1;
        continue;
      }
      if (alpha(column, row) >= solid) continue;
      const scale = reach(Math.abs(column + 0.5 - left - halfWidth), Math.abs(row + 0.5 - top - halfHeight));
      if (scale <= usual) clear.push(scale);
    }
  }
  const allowed = Math.floor(area * mostClear);
  let scale = usual;
  if (clear.length > allowed) {
    clear.sort((a, b) => a - b);
    // A pixel more on each side, or the specks that are let through would show along the corners.
    scale = clear[allowed]! - 2 / width;
  }
  // A round shape reaches further than its tile was measured, and all of that is cut away too.
  const reaches = Math.max(span(down, 0.2)[1] / width, span(across, 0.2)[1] / height);
  const isCutTooFar = scale < usual && scale < reaches * (1 - 2 * mostTrim);
  if (isCutTooFar || lost > (columns * rows - area) * mostOutside) return undefined;
  const cutIn = (1 - scale) / 2;
  return {
    x: (left + width * cutIn) / columns,
    y: (top + height * cutIn) / rows,
    width: (width * scale) / columns,
    height: (height * scale) / rows,
    isWhole: lost <= area * mostLost,
  };
}
