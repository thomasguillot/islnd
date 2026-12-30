import { describe, expect, it } from "vitest";
import { findOwnTile } from "./own-tile";

type Shape = (x: number, y: number) => number;

const side = 256;
const draw = (alpha: Shape, columns = side, rows = side) =>
  Uint8ClampedArray.from({ length: columns * rows * 4 }, (_, at) =>
    at % 4 < 3 ? 80 : alpha((((at >> 2) % columns) + 0.5) / columns, (Math.floor((at >> 2) / columns) + 0.5) / rows),
  );
const rounded = (from: number, size: number, radius: number): Shape => (x, y) => {
  const beyond = (at: number) => Math.max(from + radius - at, at - (from + size - radius), 0);
  return Math.hypot(beyond(x), beyond(y)) <= radius ? 255 : 0;
};
const macTile = rounded(100 / 1024, 824 / 1024, 185 / 1024);
const find = (shape: Shape) => findOwnTile(draw(shape), side);

describe("findOwnTile", () => {
  it("finds the tile of a Mac icon, just inside its edge", () => {
    const { x, y, width, height, isWhole } = find(macTile)!;
    expect(isWhole).toBe(true);
    expect(x).toBeCloseTo(0.107, 2);
    expect(width).toBeCloseTo(0.785, 2);
    expect([y, height]).toEqual([x, width]);
  });

  it("isn't misled by a shadow, or by a tool that lies across the edge", () => {
    const plain = find(macTile);
    expect(find((x, y) => macTile(x, y) || (y > 0.1 ? 120 : 0))).toEqual(plain);
    const withTool = find((x, y) => macTile(x, y) || (x > 0.75 && y > 0.75 ? 255 : 0));
    expect(withTool).toEqual({ ...plain, isWhole: false });
  });

  it("notices the tail of a speech bubble", () => {
    const tail: Shape = (x, y) => (y > 0.85 && y < 0.97 && Math.abs(x - 0.4) < 0.97 - y ? 255 : 0);
    expect(find((x, y) => macTile(x, y) || tail(x, y))).toMatchObject({ isWhole: false });
  });

  it("only takes a tile that covers ours up to the corners", () => {
    const withCorner = (share: number) => find(rounded(0.1, 0.8, 0.8 * share));
    expect(withCorner(0.05)).toBeDefined();
    expect(withCorner(0.24)).toBeDefined();
    expect(withCorner(0.27)).toBeUndefined();
    expect(withCorner(0.3)).toBeUndefined();
  });

  it("isn't taken in by a logo of four panes, however thin the gaps", () => {
    for (const gap of [0.06, 0.02, 0.008]) {
      const isPane = (at: number) => Math.abs(at - 0.5) > gap / 2 && Math.abs(at - 0.5) < 0.4;
      expect(find((x, y) => (isPane(x) && isPane(y) ? 255 : 0)), `${gap}`).toBeUndefined();
    }
  });

  it("leaves alone what fills the picture already, and logos", () => {
    expect(find(() => 255)).toBeUndefined();
    expect(find(rounded(0, 1, 0.22))).toBeUndefined();
    expect(find(rounded(0, 1, 0.5))).toBeUndefined();
    expect(find(rounded(0.1, 0.8, 0.4))).toBeUndefined();
    expect(find(rounded(0.3, 0.4, 0.1))).toBeUndefined();
    expect(find((x, y) => (macTile(x, y) && Math.hypot(x - 0.5, y - 0.5) > 0.2 ? 255 : 0))).toBeUndefined();
    expect(find((x, y) => (Math.abs(x - 0.5) < 0.4 && Math.abs(y - 0.5) < 0.2 ? 255 : 0))).toBeUndefined();
    expect(find(() => 0)).toBeUndefined();
    expect(findOwnTile(draw(macTile, 256, 128), 256)).toBeUndefined();
  });
});
