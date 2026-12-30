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
const ourCorner = 21.9 / 98.8;
// Where our tile would show through, as a part of it. Only a few specks don't matter.
const mostClear = 0.0003;
// What may lie beyond the tile without being missed, as a part of it.
const mostLost = 0.005;

function span(counts: number[]): [start: number, length: number] {
  const least = Math.max(...counts) * 0.4;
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

  const box = {
    x: left + width * trim,
    y: top + height * trim,
    width: width * (1 - 2 * trim),
    height: height * (1 - 2 * trim),
  };
  const radius = ourCorner * box.width;
  const beyond = (at: number, start: number, length: number) =>
    Math.max(start + radius - at, at - (start + length - radius), 0);
  let clear = 0;
  let lost = 0;
  for (let row = 0; row < rows; row += 1) {
    for (let column = 0; column < columns; column += 1) {
      // The edge itself is never quite straight, so a pixel of it doesn't count as beyond.
      const isOutside = column < left - 1 || column > left + width || row < top - 1 || row > top + height;
      if (isOutside) {
        if (alpha(column, row) >= solid) lost += 1;
        continue;
      }
      const corner = Math.hypot(beyond(column + 0.5, box.x, box.width), beyond(row + 0.5, box.y, box.height));
      if (corner <= radius && alpha(column, row) < solid) clear += 1;
    }
  }
  const area = width * height;
  if (clear > area * mostClear || lost > (columns * rows - area) * mostOutside) return undefined;
  return {
    x: box.x / columns,
    y: box.y / rows,
    width: box.width / columns,
    height: box.height / rows,
    isWhole: lost <= area * mostLost,
  };
}
