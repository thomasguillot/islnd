import { describe, expect, it } from "vitest";
import { measure } from "./shape";

describe("measure", () => {
  it("reads absolute and relative lines", () => {
    for (const path of ["M10 20H30V60H10Z", "m10,20h20v40h-20z", "M10 20L30 20 30 60 10 60z"]) {
      const { ink, x, y, ...edges } = measure(path);
      expect(edges).toEqual({ left: 10, top: 20, right: 30, bottom: 60 });
      expect([ink, x, y].map(Math.round)).toEqual([800, 20, 40]);
    }
  });

  it("subtracts holes", () => {
    expect(measure("M0 0H10V10H0ZM2 2V8H8V2Z").ink).toBeCloseTo(64, 0);
  });

  it("adds separate pieces, whichever way round they are drawn", () => {
    const { ink, x, y } = measure("M0 0H10V10H0ZM20 0V10H30V0Z");
    expect(ink).toBeCloseTo(200, 0);
    expect(x).toBeCloseTo(15, 1);
    expect(y).toBeCloseTo(5, 1);
  });

  it("counts overlapping pieces once", () => {
    expect(measure("M0 0H10V10H0ZM5 0H15V10H5Z").ink).toBeCloseTo(150, 0);
  });

  it("reads arcs whose flags run into the next number", () => {
    const circle = measure("M128,24h0A104,104,0,1,0,232,128,104.12,104.12,0,0,0,128,24Z");
    expect(circle.left).toBeCloseTo(24, 0);
    expect(circle.bottom).toBeCloseTo(232, 0);
    expect(circle.ink / (Math.PI * 104 * 104)).toBeCloseTo(1, 1);
    expect(measure("M0 5a5 5 0 1110 0a5 5 0 11-10 0z").right).toBeCloseTo(10);
  });

  it("follows curves rather than their control points", () => {
    expect(measure("M0 0C0 10 10 10 10 0Z").bottom).toBeCloseTo(7.5);
    expect(measure("M0 0Q5 10 10 0T20 0Z").top).toBeCloseTo(-5, 1);
    expect(measure("M0 0c0 10 10 10 10 0s10-10 10 0z").top).toBeCloseTo(-7.5);
  });
});
