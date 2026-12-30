import { expect, it } from "vitest";
import { perforated } from "./stamp";

it("tears its holes, turns four corners and ends where it began", () => {
  const path = perforated({ across: 4, down: 5, pitch: 44, hole: 12, corner: 5 }, 0, 0);
  expect(path.match(/a/g)).toHaveLength(18 + 4);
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
