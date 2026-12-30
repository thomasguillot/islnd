import { expect, it } from "vitest";
import { perforated } from "./stamp";

it("tears a hole for every tooth and ends where it began", () => {
  const path = perforated(40, 48, 4, 5, 2.8, 0, 0);
  expect(path.match(/a/g)).toHaveLength(18);
  let [x, y] = [0, 0];
  for (const [, command, values] of path.matchAll(/([hva])([^hvaZ]*)/g)) {
    const numbers = values!.trim().split(" ").map(Number);
    if (command === "h") x += numbers[0]!;
    else if (command === "v") y += numbers[0]!;
    else [x, y] = [x + numbers.at(-2)!, y + numbers.at(-1)!];
  }
  expect(x).toBeCloseTo(0, 5);
  expect(y).toBeCloseTo(0, 5);
});
