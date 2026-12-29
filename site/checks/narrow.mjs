import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium, webkit } from "playwright-core";
import { PNG } from "pngjs";
import { apca, toRgb } from "../../packages/ui/src/contrast.fixture.ts";

const widths = Array.from({ length: 81 }, (_, index) => 320 + index);
const partsPerBrowser = 4;
const oneRowFrom = 360;
const clearance = 8;
const leastContrast = 75;
const deepWater = ["#125f73", "#146378"].map(toRgb);

const dist = fileURLToPath(new URL("../dist", import.meta.url));
const types = { ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".woff2": "font/woff2" };
const server = createServer(async (request, response) => {
  const path = normalize(new URL(request.url, "http://localhost").pathname);
  try {
    const file = join(dist, path === "/" ? "index.html" : path);
    const body = await readFile(file);
    response.writeHead(200, { "content-type": types[extname(file)] });
    response.end(body);
  } catch {
    response.writeHead(404).end();
  }
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const address = `http://127.0.0.1:${server.address().port}/`;

const pixels = async (page) => PNG.sync.read(await page.screenshot());

function* within(image, box, margin) {
  const bottom = Math.min(image.height, Math.ceil(box.bottom + margin));
  const right = Math.min(image.width, Math.ceil(box.right + margin));
  for (let y = Math.max(0, Math.floor(box.top - margin)); y < bottom; y++) {
    for (let x = Math.max(0, Math.floor(box.left - margin)); x < right; x++) {
      const at = (y * image.width + x) * 4;
      yield [image.data[at], image.data[at + 1], image.data[at + 2]];
    }
  }
}

const isDeep = (color) => deepWater.some((water) => water.every((value, at) => Math.abs(value - color[at]) <= 2));

async function measure(page, width) {
  await page.setViewportSize({ width, height: 800 });
  await page.goto(address);
  await page.locator(".water.hero.live").waitFor();
  await page.evaluate(() => document.fonts.ready);

  const boxes = await page.evaluate(() => {
    const plain = ({ top, bottom, left, right }) => ({ top, bottom, left, right });
    const textOf = (element) => {
      const range = document.createRange();
      range.selectNodeContents(element);
      return [...range.getClientRects()].map(plain);
    };
    const hex = (element) =>
      `#${getComputedStyle(element).color.match(/\d+/g).slice(0, 3).map((part) => Number(part).toString(16).padStart(2, "0")).join("")}`;
    const facts = document.querySelector(".intro .facts");
    return [
      { name: "facts", color: hex(facts), shapes: textOf(facts), text: textOf(facts) },
      ...[...document.querySelectorAll(".intro .button")].map((button) => ({
        name: button.textContent,
        color: hex(button),
        shapes: [plain(button.getBoundingClientRect())],
        text: textOf(button),
      })),
    ];
  });

  const problems = [];
  const [, first, second] = boxes;
  if (width >= oneRowFrom && first.shapes[0].top !== second.shapes[0].top) problems.push("the buttons are on two rows");

  const hide = await page.addStyleTag({ content: ".intro { visibility: hidden }" });
  const water = await pixels(page);
  for (const { name, shapes } of boxes) {
    if (shapes.some((shape) => [...within(water, shape, clearance)].some((color) => !isDeep(color)))) {
      problems.push(`${name}: not only deep water behind and around it`);
    }
  }
  await hide.evaluate((style) => style.remove());

  await page.addStyleTag({ content: ".intro .facts, .intro .button { color: transparent !important; transition: none !important }" });
  const ground = await pixels(page);
  for (const { name, color, text } of boxes) {
    let lowest = Infinity;
    for (const box of text) for (const behind of within(ground, box, 0)) lowest = Math.min(lowest, apca(toRgb(color), behind));
    if (lowest < leastContrast) problems.push(`${name}: APCA ${lowest.toFixed(1)}`);
  }
  return problems;
}

const failures = [];
const started = Date.now();
await Promise.all(
  [chromium, webkit].map(async (type) => {
    const browser = await type.launch();
    const left = [...widths];
    await Promise.all(
      Array.from({ length: partsPerBrowser }, async () => {
        const page = await browser.newPage({ reducedMotion: "reduce" });
        for (let width = left.shift(); width; width = left.shift()) {
          for (const problem of await measure(page, width)) failures.push(`${type.name()} ${width} ${problem}`);
        }
      }),
    );
    await browser.close();
  }),
);
server.close();

console.log(failures.sort().join("\n"));
console.log(`${widths.length} widths in Chromium and WebKit, ${failures.length} problems, ${Math.round((Date.now() - started) / 1000)} s`);
process.exitCode = failures.length ? 1 : 0;
