import { isSquare } from "./picture";

export type Box = { x: number; y: number; width: number; height: number };

const solid = 230;
// Less than any rounded tile has, and more than a circle does.
const leastInside = 0.93;
// Leaves room for a tool that lies across the edge, as on some of Apple's icons.
const mostOutside = 0.15;
const tileShare = { least: 0.6, most: 0.97 };
// Takes the rim with it, and what shows where the corners aren't quite the same.
const trim = 0.012;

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
export function findOwnTile(data: Uint8ClampedArray, columns: number): Box | undefined {
  const rows = data.length / 4 / columns;
  const across = new Array<number>(rows).fill(0);
  const down = new Array<number>(columns).fill(0);
  const isSolid = (column: number, row: number) => data[(row * columns + column) * 4 + 3]! >= solid;
  let all = 0;
  for (let row = 0; row < rows; row += 1) {
    for (let column = 0; column < columns; column += 1) {
      if (!isSolid(column, row)) continue;
      across[row]! += 1;
      down[column]! += 1;
      all += 1;
    }
  }
  if (all === 0) return undefined;
  const [top, height] = span(across);
  const [left, width] = span(down);
  let inside = 0;
  for (let row = top; row < top + height; row += 1) {
    for (let column = left; column < left + width; column += 1) inside += Number(isSolid(column, row));
  }
  const share = Math.max(width / columns, height / rows);
  const isTile =
    isSquare({ width: columns, height: rows }) &&
    isSquare({ width, height }) &&
    share >= tileShare.least &&
    share <= tileShare.most &&
    inside >= width * height * leastInside &&
    all - inside <= (columns * rows - width * height) * mostOutside;
  if (!isTile) return undefined;
  return {
    x: (left + width * trim) / columns,
    y: (top + height * trim) / rows,
    width: (width * (1 - 2 * trim)) / columns,
    height: (height * (1 - 2 * trim)) / rows,
  };
}
