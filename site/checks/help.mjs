import { chromium, webkit } from "playwright-core";
import { serve } from "./serve.mjs";

const widths = [320, 390, 700, 768, 1100, 1440];

const { address, close } = await serve();
const failures = [];

for (const type of [chromium, webkit]) {
  const browser = await type.launch();
  const fail = (problem) => failures.push(`${type.name()}: ${problem}`);
  for (const javaScriptEnabled of [true, false]) {
    const context = await browser.newContext({ javaScriptEnabled, reducedMotion: "reduce" });
    const page = await context.newPage();
    let isOnHelp = true;
    page.on("console", (message) => message.type() === "error" && fail(message.text()));
    page.on("pageerror", (error) => fail(error.message));
    page.on("request", (request) => {
      const url = request.url();
      if (!url.startsWith(address) && !url.startsWith("data:")) fail(`asks for ${url}`);
      if (isOnHelp && /\/(mount|geist)\./.test(url)) fail(`needs ${url}`);
    });
    for (const width of widths) {
      await page.setViewportSize({ width, height: 800 });
      const answer = await page.goto(`${address}help/`);
      if (!answer.headers()["content-security-policy"]) fail("has no policy");
      const at = `${width} px${javaScriptEnabled ? "" : " without JavaScript"}`;
      const sizes = await page.evaluate(() => [document.documentElement.scrollWidth, innerWidth]);
      if (sizes[0] > sizes[1]) fail(`${at}: ${sizes[0]} px wide`);
      for (const text of await page.locator(".question :is(h3, p)").all()) {
        if (!(await text.isVisible())) fail(`${at}: hides "${await text.innerText()}"`);
      }
    }
    await page.goto(`${address}help/#downloads`);
    await page.waitForTimeout(300);
    const top = await page.locator("#downloads").evaluate((question) => question.getBoundingClientRect().top);
    if (top < 0 || top > 100) fail(`#downloads leads to ${Math.round(top)} px from it`);
    isOnHelp = false;
    await page.getByRole("link", { name: "Back to the front page" }).click();
    await page.waitForURL(address);
    if (!javaScriptEnabled) {
      await page.getByRole("navigation", { name: "Footer" }).getByRole("link", { name: "Help" }).click();
      await page.waitForURL(`${address}help/`);
    }
    await context.close();
  }
  await browser.close();
}
close();

console.log(failures.join("\n"));
console.log(`${widths.length} widths in Chromium and WebKit, with and without JavaScript, ${failures.length} problems`);
process.exitCode = failures.length ? 1 : 0;
