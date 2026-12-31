import { chromium, webkit } from "playwright-core";
import { serve } from "./serve.mjs";

const breakpoints = [389, 700, 880, 1100, 1180];
const widths = [...Array.from({ length: 57 }, (_, index) => 320 + index * 20), ...breakpoints.flatMap((width) => [width, width + 1])];

const { address, close } = await serve();
const failures = [];

await Promise.all(
  [chromium, webkit].map(async (type) => {
    const browser = await type.launch();
    const page = await browser.newPage({ reducedMotion: "reduce" });
    await page.goto(address);
    await page.evaluate(() => document.fonts.ready);
    for (const width of widths) {
      await page.setViewportSize({ width, height: 800 });
      const cut = await page.evaluate(() =>
        [...document.querySelectorAll(".single-tab strong, .library li > span:last-child, .banner span, .wall span")]
          .filter((element) => element.checkVisibility() && element.scrollWidth > element.clientWidth)
          .map((element) => element.textContent),
      );
      for (const text of cut) failures.push(`${type.name()} ${width}: ${text}`);
    }
    await browser.close();
  }),
);
close();

console.log(failures.join("\n"));
console.log(`${widths.length} widths in Chromium and WebKit, ${failures.length} cut off`);
process.exitCode = failures.length ? 1 : 0;
