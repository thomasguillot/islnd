import { isDeepStrictEqual } from "node:util";
import { chromium, webkit } from "playwright-core";
import { lowestContrast, pixels, setMedia, within } from "./pixels.mjs";
import { serve } from "./serve.mjs";

const leastContrast = 75;
const labels = { "is-white": "#12343d", "is-clear": "#ffffff" };
const glassScript = /\/mount\.[^/]+\.js$/;

const { address, close } = await serve();
const failures = [];

const boxes = (page) =>
  page.evaluate(() =>
    [...document.querySelectorAll(".hero *, .maker *")]
      .filter((element) => element.localName !== "canvas" && !element.closest(".island"))
      .map((element) => {
        const { x, y, width, height } = element.getBoundingClientRect();
        return [element.localName, element.className.baseVal ?? element.className, x, y + scrollY, width, height].join(" ");
      }),
  );

const ready = (page, part) => page.locator(`[data-glass="${part}"][data-glass-ready], [data-glass="${part}"] [data-glass-ready]`).first().waitFor();

async function open(browser, options = {}, prepare = async () => {}) {
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 }, ...options });
  const problems = [];
  const scripts = [];
  page.on("console", (message) => message.type() === "error" && problems.push(message.text()));
  page.on("pageerror", (error) => problems.push(error.message));
  page.on("request", (request) => {
    const url = request.url();
    if (!url.startsWith(address) && !url.startsWith("data:")) problems.push(`asks for ${url}`);
    if (glassScript.test(url)) scripts.push(url);
  });
  await prepare(page);
  await page.goto(address);
  return { page, problems, scripts };
}

async function readLabels(browser, isSolid) {
  const { page, problems } = await open(browser, { bypassCSP: true }, (page) => setMedia(page, false, isSolid));
  let least = Infinity;
  await ready(page, "buttons");
  await page.waitForTimeout(600);
  await page.addStyleTag({ content: ".button { color: transparent !important }" });
  for (const [under, isPressed] of [[null], ["is-white"], ["is-white", true], ["is-clear"], ["is-clear", true]]) {
    if (under) await page.locator(`.button.${under}`).hover();
    if (isPressed) await page.mouse.down();
    for (let moment = 0; moment < 6; moment++) {
      await page.waitForTimeout(150);
      const image = await pixels(page);
      for (const [kind, color] of Object.entries(labels)) {
        const text = await page.locator(`.button.${kind}`).evaluate((button) => {
          const range = document.createRange();
          range.selectNodeContents(button.lastChild);
          const { top, bottom, left, right } = range.getBoundingClientRect();
          return [{ top, bottom, left, right }];
        });
        const lowest = lowestContrast(image, color, text);
        least = Math.min(least, lowest);
        if (lowest < leastContrast) problems.push(`${kind}, ${isPressed ? "press" : "pointer"} on ${under}: APCA ${lowest.toFixed(1)}`);
      }
    }
    if (isPressed) {
      await page.mouse.move(5, 5);
      await page.mouse.up();
    }
  }
  console.log(`    lowest APCA ${least.toFixed(1)}`);
  return problems;
}

const checks = {
  async "takes over without moving anything, and keeps what was typed and the focus"(browser) {
    let release;
    const held = new Promise((resolve) => (release = resolve));
    const { page, problems } = await open(browser, { reducedMotion: "reduce" }, (page) =>
      page.route(glassScript, async (route) => {
        await held;
        await route.continue();
      }),
    );
    await page.locator("#address").fill("example.com");
    await page.locator("#app-name").fill("Mine");
    await page.locator("#app-name").press("ArrowLeft");
    const before = await boxes(page);
    release();
    await ready(page, "name");
    await ready(page, "address");
    await page.waitForTimeout(500);
    const after = await boxes(page);
    const moved = before.filter((box, at) => box !== after[at]);
    if (!isDeepStrictEqual(before, after)) problems.push(`moved: ${moved.slice(0, 3).join(" | ")}`);
    const kept = await page.evaluate(() => {
      const field = document.activeElement;
      return [document.querySelector("#address").value, field.id, field.value, field.selectionStart].join(" ");
    });
    if (kept !== "example.com app-name Mine 3") problems.push(`kept only: ${kept}`);
    await page.keyboard.type("x");
    const name = await page.locator(".result [data-app-name]").textContent();
    if (name !== "Minxe") problems.push(`the page didn't hear the typing after it: ${name}`);
    await page.locator("#address").fill("mail.example.org");
    const suggested = await page.locator("#app-name").inputValue();
    if (suggested !== "Minxe") problems.push(`the picked name was replaced by ${suggested}`);
    return problems;
  },

  "the labels can be read at any moment": (browser) => readLabels(browser, false),

  "the labels can be read with Reduce transparency": (browser) => (browser.browserType() === chromium ? readLabels(browser, true) : []),

  async "the glass sees the water move, and stops with Reduce motion"(browser) {
    const { page, problems } = await open(browser, { bypassCSP: true });
    await ready(page, "buttons");
    const looks = () =>
      page.evaluate(async () => {
        let count = 0;
        const button = document.querySelector(".button.is-clear");
        const hear = () => count++;
        button.addEventListener("glass-measure", hear);
        await new Promise((resolve) => setTimeout(resolve, 1000));
        button.removeEventListener("glass-measure", hear);
        return count;
      });
    const moving = await looks();
    if (moving < 1) problems.push(`the glass was told ${moving} times in a second`);
    const clear = await page.locator(".button.is-clear").boundingBox();
    const middle = { top: clear.y + 6, bottom: clear.y + 8, left: clear.x + 60, right: clear.x + 62 };
    await page.addStyleTag({ content: ".water.hero { background: #c00 } .water.hero canvas:first-child { opacity: 0 !important }" });
    await page.waitForTimeout(1000);
    const [[red, green]] = within(await pixels(page), middle, 0);
    if (red < 120 || green > 90) problems.push(`the glass doesn't show what is behind it: ${red} ${green}`);
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.waitForTimeout(300);
    const [one, still] = [await pixels(page), await looks()];
    if (still !== 0) problems.push(`told ${still} times with Reduce motion`);
    if (!one.data.equals((await pixels(page)).data)) problems.push("something moves with Reduce motion");
    return problems;
  },

  async "without WebGL 2 the page stays as it is, and the glass isn't loaded"(browser) {
    const { page, problems, scripts } = await open(browser, {}, (page) =>
      page.addInitScript(() => {
        const real = HTMLCanvasElement.prototype.getContext;
        HTMLCanvasElement.prototype.getContext = function (kind, ...rest) {
          return kind === "webgl2" ? null : real.call(this, kind, ...rest);
        };
      }),
    );
    await page.waitForTimeout(3000);
    if (scripts.length) problems.push("the glass was loaded");
    await page.locator("#address").fill("example.com");
    if ((await page.locator("#app-name").inputValue()) !== "Example") problems.push("the maker doesn't work");
    return problems;
  },
};

for (const type of [chromium, webkit]) {
  const browser = await type.launch();
  for (const [name, check] of Object.entries(checks)) {
    const problems = await Promise.resolve(check(browser)).catch((error) => [error.message.split("\n")[0]]);
    console.log(`${problems.length ? "FAIL" : "ok"}  ${type.name()}: ${name}${problems.map((problem) => `\n      ${problem}`).join("")}`);
    failures.push(...problems);
  }
  await browser.close();
}
close();
process.exitCode = failures.length ? 1 : 0;
