import { chromium, webkit } from "playwright-core";
import { toRgb } from "../../packages/ui/src/contrast.fixture.ts";
import { lowestContrast, pixels, setMedia, within } from "./pixels.mjs";
import { serve } from "./serve.mjs";

const widths = Array.from({ length: 81 }, (_, index) => 320 + index);
const partsPerBrowser = 4;
const oneRowFrom = 360;
const clearance = 8;
const leastContrast = 75;
const deepWater = ["#125f73", "#146378"].map(toRgb);

const { address, close } = await serve();

const isDeep = (color) => deepWater.some((water) => water.every((value, at) => Math.abs(value - color[at]) <= 2));

async function measure(page, width) {
  await page.setViewportSize({ width, height: 800 });
  await page.goto(address);
  await page.locator(".water.hero.live").waitFor();
  await page.locator(".button.is-clear[data-glass-ready]").waitFor();
  await page.evaluate(() => document.fonts.ready);

  const boxes = await page.evaluate(() => {
    const plain = ({ top, bottom, left, right }) => ({ top, bottom, left, right });
    const textOf = (element) => {
      const range = document.createRange();
      range.selectNodeContents(element.lastChild);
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
    const lowest = lowestContrast(ground, color, text);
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
        const page = await browser.newPage({ reducedMotion: "reduce", bypassCSP: true });
        await setMedia(page, true, false);
        for (let width = left.shift(); width; width = left.shift()) {
          for (const problem of await measure(page, width)) failures.push(`${type.name()} ${width} ${problem}`);
        }
      }),
    );
    await browser.close();
  }),
);
close();

console.log(failures.sort().join("\n"));
console.log(`${widths.length} widths in Chromium and WebKit, ${failures.length} problems, ${Math.round((Date.now() - started) / 1000)} s`);
process.exitCode = failures.length ? 1 : 0;
