import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { apca, toRgb } from "../packages/ui/src/contrast.ts";
import { color, layers } from "./build-disk-picture.mjs";
import { app, applications, label, picture } from "./disk-layout.mjs";

const layerAt = (x, y) => layers.filter(([, field]) => field(x, y) < 0).at(-1)?.[0];

test("the names are on the lagoon, where black and white both read", () => {
  for (const place of [app, applications]) {
    const { left, right, top, bottom } = label(place);
    for (let x = left; x <= right; x += 2) for (let y = top; y <= bottom; y += 2) assert.equal(layerAt(x, y), "inner", `${x}, ${y}`);
  }
  for (const ink of ["#000000", "#ffffff"]) assert.ok(apca(toRgb(ink), toRgb(color("inner"))) >= 50);
});

test("the picture has a size for each kind of screen", () => {
  const info = execFileSync("tiffutil", ["-info", fileURLToPath(new URL("../assets/disk.tiff", import.meta.url))], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] });
  const { width, height } = picture;
  const sizes = [...info.matchAll(/Image Width: (\d+) Image Length: (\d+)\s+Resolution: (\d+)/g)].map((found) => found.slice(1).map(Number));
  assert.deepEqual(sizes, [
    [width, height, 72],
    [2 * width, 2 * height, 144],
  ]);
});
