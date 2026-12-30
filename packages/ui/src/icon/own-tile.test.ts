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

  const { x: inside } = find(macTile)!;
  const corner = (share: number) => rounded(0.1, 0.8, 0.8 * share);
  const squircle = (power: number): Shape => (x, y) =>
    Math.abs((x - 0.5) / 0.4) ** power + Math.abs((y - 0.5) / 0.4) ** power <= 1 ? 255 : 0;
  const trimOf = (shape: Shape) => (find(shape)!.x - 0.1) / 0.8;
  const showsThrough = (shape: Shape) => {
    const { x, y, width, height } = find(shape)!;
    const radius = (21.9 / 98.8) * width;
    const beyond = (at: number, start: number, length: number) =>
      Math.max(start + radius - at, at - (start + length - radius), 0);
    const alpha = draw(shape);
    return alpha.filter((value, at) => {
      if (at % 4 !== 3 || value === 255) return false;
      const [across, down] = [(((at >> 2) % side) + 0.5) / side, (Math.floor((at >> 2) / side) + 0.5) / side];
      return Math.hypot(beyond(across, x, width), beyond(down, y, height)) <= radius;
    }).length;
  };

  it("cuts no further in than before where the corners are like ours", () => {
    expect(inside).toBeCloseTo(0.1069, 3);
    for (const share of [0.05, 0.22, 0.24]) expect(trimOf(corner(share)), `${share}`).toBeCloseTo(0.012, 2);
    expect(trimOf(squircle(5))).toBeCloseTo(0.012, 2);
  });

  it("cuts further into a tile with rounder corners, until ours is covered", () => {
    const shapes = [corner(0.25), corner(0.28), corner(0.3), squircle(4), squircle(3.6)];
    for (const [index, shape] of shapes.entries()) {
      expect(showsThrough(shape), `${index}`).toBeLessThanOrEqual(12);
      expect(trimOf(shape), `${index}`).toBeLessThanOrEqual(0.05);
      expect(find(shape)!.isWhole, `${index}`).toBe(true);
    }
    expect(trimOf(corner(0.28))).toBeGreaterThan(0.015);
    expect(trimOf(corner(0.3))).toBeGreaterThan(trimOf(corner(0.28)));
    expect(trimOf(corner(0.3))).toBeLessThan(0.035);
    expect(trimOf(corner(0.34))).toBeGreaterThan(0.036);
    expect(trimOf(corner(0.34))).toBeLessThanOrEqual(0.05);
  });

  it("isn't thrown off by a few clear specks inside a tile with rounder corners", () => {
    const isSpeck: Shape = (x, y) => (Math.abs(x - 0.5) < 3.1 / side && Math.abs(y - 0.5) < 0.6 / side ? 1 : 0);
    const withSpecks: Shape = (x, y) => (isSpeck(x, y) ? 0 : corner(0.3)(x, y));
    const specks = draw(isSpeck).filter((value, at) => at % 4 === 3 && value === 1).length;
    expect(specks).toBeGreaterThan(3);
    expect(find(withSpecks)).toBeDefined();
    expect(trimOf(withSpecks)).toBeCloseTo(trimOf(corner(0.3)), 2);
  });

  it("doesn't cut away much to make a tile of a rounder shape", () => {
    for (const share of [0.4, 0.45]) expect(find(corner(share)), `${share}`).toBeUndefined();
    const shield: Shape = (x, y) =>
      y > 0.1 && Math.abs(x - 0.5) < (y < 0.5 ? 0.4 : 0.4 * Math.sqrt(Math.max(0, 1 - ((y - 0.5) / 0.4) ** 2)))
        ? 255
        : 0;
    expect(find(shield)).toBeUndefined();
    expect(find(squircle(2.5))).toBeUndefined();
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
