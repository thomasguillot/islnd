// Draws the sea behind the icons in the disk image: node scripts/build-disk-picture.mjs
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { distanceToCoast } from "../site/src/lib/coast.ts";
import { app, applications, picture } from "./disk-layout.mjs";

const css = readFileSync(new URL("../site/src/components/base.css", import.meta.url), "utf8");
export const color = (name) => new RegExp(`--${name}: (#[0-9a-f]{6});`).exec(css)[1];

const coast = ([left, top], [width, height], seed) => (x, y) => {
  const [across, down] = [(x - left) / width, (y - top) / height];
  return distanceToCoast(Math.atan2(down, across), seed, Math.hypot(across, down)) * Math.min(width, height);
};

const strokes = (width, ...lines) => (x, y) =>
  Math.min(
    ...lines.map(([left, top, right, bottom]) => {
      const [across, down] = [right - left, bottom - top];
      const along = ((x - left) * across + (y - top) * down) / (across ** 2 + down ** 2);
      const t = Math.min(1, Math.max(0, along));
      return Math.hypot(x - left - across * t, y - top - down * t);
    }),
  ) - width;

const uneven = (field, much) => (x, y) =>
  field(x, y) - much * (Math.sin(x / 13 + 1.3) + Math.sin(y / 11 + 3) + 0.6 * Math.sin((x + y) / 7 + 5.3));

const grown = (field, by) => (x, y) => field(x, y) - by;

const joined = (fields, reach = 0) => (x, y) =>
  fields
    .map((field) => field(x, y))
    .reduce((a, b) => Math.min(a, b) - (reach && Math.max(reach - Math.abs(a - b), 0) ** 2 / reach / 4));

const [x, y] = [(app[0] + applications[0]) / 2, app[1]];
const arrow = uneven(strokes(8.5, [x - 46, y, x + 40, y], [x + 11, y - 34, x + 43, y], [x + 11, y + 34, x + 43, y]), 0.6);

const beaches = [coast([app[0], y - 1], [128, 119], 6), coast([applications[0], y - 1], [144, 118], 3.9)];
const lagoons = [coast([app[0], y + 13], [190, 182], 2.4), coast([applications[0], y + 13], [194, 182], 5.1)];
const islets = [
  [[56, 52], [19, 15], 2.4],
  [[608, 361], [25, 19], 6],
  [[573, 381], [9, 8], 0.4],
  [[272, 348], [13, 11], 1.9],
].map((islet) => coast(...islet));

export const layers = [
  ["outer", joined([joined([...lagoons.map((lagoon) => grown(lagoon, 26)), grown(arrow, 32)], 44), joined(islets.map((islet) => grown(islet, 15)), 14)])],
  ["inner", joined([...lagoons, grown(arrow, 16), ...islets.map((islet) => grown(islet, 7))])],
  ["wet-sand", joined([...beaches, grown(arrow, 6.5), ...islets])],
  ["land", joined([arrow, grown(islets[1], -4.5)])],
];

/** The line around everything below zero, by marching squares. */
function shoreline(field) {
  const step = 2;
  const margin = 60;
  const columns = (picture.width + 2 * margin) / step;
  const rows = (picture.height + 2 * margin) / step;
  const heights = Array.from({ length: rows + 1 }, (_, row) =>
    Array.from({ length: columns + 1 }, (_, column) =>
      row % rows === 0 || column % columns === 0 ? 99 : field(column * step - margin, row * step - margin),
    ),
  );
  const next = new Map();
  const points = new Map();
  const crossing = (from, to) => {
    const [a, b] = [from, to].sort(([c1, r1], [c2, r2]) => c1 - c2 || r1 - r2);
    const [high, low] = [heights[a[1]][a[0]], heights[b[1]][b[0]]];
    const t = high / (high - low);
    points.set(`${a},${b}`, [0, 1].map((axis) => (a[axis] + (b[axis] - a[axis]) * t) * step - margin));
    return `${a},${b}`;
  };
  for (let row = 0; row < rows; row++) {
    for (let column = 0; column < columns; column++) {
      const corners = [[column, row], [column + 1, row], [column + 1, row + 1], [column, row + 1]];
      const [entries, exits] = [[], []];
      corners.forEach((from, side) => {
        const to = corners[(side + 1) % 4];
        const [here, there] = [from, to].map(([c, r]) => heights[r][c] < 0);
        if (here !== there) (here ? exits : entries).push(crossing(from, to));
      });
      exits.forEach((exit, index) => next.set(exit, entries[index]));
    }
  }

  const middle = (a, b) => [0, 1].map((axis) => ((a[axis] + b[axis]) / 2).toFixed(1)).join(" ");
  let path = "";
  while (next.size > 0) {
    const ring = [];
    for (let [at] = next.keys(); next.has(at); ) {
      ring.push(points.get(at));
      const to = next.get(at);
      next.delete(at);
      at = to;
    }
    const kept = ring.filter((_, index) => index % 4 === 0);
    const curves = kept.map((point, index) => `Q${point.map((value) => value.toFixed(1)).join(" ")} ${middle(point, kept[(index + 1) % kept.length])}`);
    path += `M${middle(kept.at(-1), kept[0])}${curves.join("")}Z`;
  }
  return path;
}

export function svg() {
  const { width, height } = picture;
  const paths = layers.map(([name, field]) => `<path fill="${color(name)}" d="${shoreline(field)}"/>`);
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}"><path fill="${color("deep")}" d="M0 0h${width}v${height}H0z"/>${paths.join("")}</svg>`;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const work = mkdtempSync(join(tmpdir(), "disk-picture-"));
  const out = fileURLToPath(new URL("../assets/disk.tiff", import.meta.url));
  try {
    const sizes = [1, 2].map((scale) => {
      const [png, tiff] = ["png", "tiff"].map((kind) => join(work, `${scale}.${kind}`));
      execFileSync("rsvg-convert", ["--zoom", String(scale), "--output", png], { input: svg() });
      const dpi = String(72 * scale);
      execFileSync("sips", ["-s", "format", "tiff", "-s", "formatOptions", "lzw", "-s", "dpiWidth", dpi, "-s", "dpiHeight", dpi, "-m", "/System/Library/ColorSync/Profiles/sRGB Profile.icc", png, "--out", tiff], { stdio: "ignore" });
      return tiff;
    });
    execFileSync("tiffutil", ["-cat", ...sizes, "-out", out], { stdio: "ignore" });
    console.log("assets/disk.tiff");
  } finally {
    rmSync(work, { recursive: true });
  }
}
