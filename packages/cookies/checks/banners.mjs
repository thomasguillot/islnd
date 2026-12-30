// What the script does with banners, in WebKit without a window. That a page can't see or reach it
// only shows in a made app: scripts/check-app.sh cookies.
import { readFileSync } from "node:fs";
import { createServer } from "node:http";
import { webkit } from "playwright-core";

const read = (path) => readFileSync(new URL(`../../../runtime/${path}`, import.meta.url), "utf8");
const page = read("tests/fixtures/cookies.html");
const rules = read("cookies/page-rules.js");
const frameRules = read("cookies/frame-rules.js");
const script = read("cookies/reject.js").replace('"__SIGN_IN__"', '"id.localhost","127.0.0.1/sign-in"');

const server = createServer(({ url }, answer) => {
  answer.setHeader("Content-Type", "text/html; charset=utf-8");
  answer.end(url.includes("?") && !url.startsWith("/sent") ? page : "<title>elsewhere</title>");
}).listen(0, "127.0.0.1");
await new Promise((resolve) => server.once("listening", resolve));
const home = `http://127.0.0.1:${server.address().port}`;
const at = (kind) => `${home}/cookies?${kind}`;

const browser = await webkit.launch({ headless: true });
const only = process.argv.slice(2);
const source = `addEventListener("DOMContentLoaded", () => {if (top === window) {${rules}}\n${frameRules}\n${script}});`;
let passed = 0;
let failed = 0;

function report(name, seen, wanted) {
  const isRight = seen === wanted;
  if (isRight) passed++;
  else failed++;
  console.log(`${isRight ? "ok    " : "FAILED"} ${name}: ${seen}${isRight ? "" : `, not ${wanted}`}`);
}

/** Opens a page and compares its title after some time, in which nothing more than wanted may happen. */
async function check(name, address, wanted, { wait = 6000, isOn = true } = {}) {
  if (only.length > 0 && !only.some((kind) => address.endsWith(`?${kind}`))) return;
  const context = await browser.newContext();
  if (isOn) await context.addInitScript(source);
  const tab = await context.newPage();
  await tab.goto(address);
  await tab.waitForTimeout(wait);
  report(name, await tab.title(), wanted);
  await context.close();
}

const fixed = "position: fixed; bottom: 0; width: 600px; height: 200px";
/** Built like the banners of these sites, whose rules only work at their addresses. Nothing is asked for there. */
const sites = {
  "https://www.google.com/": `<div id="xe7COe" class="HTjtHe" role="dialog" style="position: absolute"><div style="${fixed}">
    Nous utilisons des cookies <button id="L2AGLb">Tout accepter</button><button id="W0wltc">Tout refuser</button></div></div>`,
  "https://www.airbnb.fr/": `<div data-testid="main-cookies-banner-container" style="${fixed}"><section><div><div>
    ${"Nous utilisons des cookies pour personnaliser le contenu. ".repeat(5)}</div><div><div><button>Accepter tout</button></div><div><button>Uniquement les cookies nécessaires</button>
    </div></div></div></section></div><p>${"The page goes on. ".repeat(200)}</p>`,
  "https://www.notion.com/": `<div id="transcend-consent-manager"><template shadowrootmode="open">
    <div id="consentManagerMainDialog" style="${fixed}">We use cookies <button>Accept all</button><button>Reject all</button></div>
    </template></div>`,
  "https://www.ikea.com/": `<ikea-cookie-consent><template shadowrootmode="open"><section id="consent-banner" style="${fixed}">
    Nos cookies <button id="consent-banner-close">Continuer sans accepter</button></section></template></ikea-cookie-consent>`,
  "https://github.com/": `<header style="height: 60px">Menu</header><div id="wcpConsentBannerCtrl" style="${fixed}">Optional cookies
    <div><button>Accept</button><button>Reject</button></div></div>`,
};

/** Opens such a page and says what was pressed. */
async function checkSite(address, wanted) {
  const context = await browser.newContext();
  await context.route("**/*", (route) =>
    route.fulfill({
      contentType: "text/html; charset=utf-8",
      body: `<!doctype html><body>${sites[address]}<script>const pressed = [];
        const all = [...document.querySelectorAll("*")].flatMap((one) => [one, ...(one.shadowRoot?.querySelectorAll("*") ?? [])]);
        for (const one of all) if (one.localName === "button") one.onclick = () => (document.title = (pressed.push(one.innerText), pressed.join()));
        </script>`,
    }),
  );
  await context.addInitScript(source);
  const tab = await context.newPage();
  await tab.goto(address);
  await tab.waitForTimeout(6000);
  report(`the banner of ${address}`, await tab.title(), wanted);
  await context.close();
}

const stays = (name, ...kinds) => kinds.map((kind) => check(`${name} (${kind})`, at(kind), `${kind}: waiting`));
const checks = [
  () => check("a banner is rejected", at("page"), "page: rejected"),
  () => check("so is one that comes later", at("late"), "late: rejected", { wait: 8000 }),
  () => check("and one in a frame of another site", at("frame"), "frame: frame-rejected"),
  () => check("and one that has to be scrolled for its button", at("long"), "long: rejected"),
  () => check("one that stays is pressed only once", at("stays"), "stays: rejected", { wait: 9000 }),
  () => check("also when its rule would press again", at("slow"), "slow: rejected", { wait: 9000 }),
  () => check("choices aren't saved as they are", `${home}/privacy-manager/index.html?manager&message_id=1`, "manager: waiting"),
  () => check("nor opened to accept and save", at("settings"), "settings: waiting", { wait: 9000 }),
  () => check("a page that loads again each time is answered once", at("again"), "again: 2", { wait: 9000 }),
  () => check("a form that the page handles itself is left to it", at("handled"), "handled: pressed handled"),
  () => check("a form is never sent, not to its own site", at("same"), "same: pressed"),
  () => check("not to another one", at("form"), "form: pressed"),
  () => check("nor to one that the page's base names", at("based"), "based: pressed"),
  () => check("without the script, nothing happens", at("page"), "page: waiting", { isOn: false }),
  () => check("nor where people sign in", at("page").replace("127.0.0.1", "id.localhost"), "page: waiting"),
  () => check("nor under such a path", `${home}/sign-in?page`, "page: waiting"),
  ...[
    ["a banner with no way to reject at once stays", "only", "choices", "notice", "unknown"],
    ["what says something else isn't pressed", "lie", "login", "remove", "changes", "subscribe", "name", "icon", "file"],
    ["nor what costs money", "wall"],
    ["nor what can't be seen or pressed", "hidden", "behind", "clear", "outside", "covered"],
    ["nor what isn't about cookies", "review", "tool"],
    ["nor what is in the middle of a page", "post"],
    ["nor what stands for something else", "label", "publish", "labeled", "link", "drawn", "base"],
    ["nor what is in a form that goes on around it", "compose"],
    ["a page that breaks the script hears nothing", "broken", "replaced"],
  ].flatMap(([name, ...kinds]) => kinds.map((kind) => () => stays(name, kind)[0])),
];

if (only.length === 0) {
  const words = ["Tout refuser", "Uniquement les cookies nécessaires", "Reject all", "Continuer sans accepter", "Reject"];
  checks.push(...Object.keys(sites).map((address, at) => () => checkSite(address, words[at])));
}
const waiting = [...checks];
await Promise.all(
  Array.from({ length: 8 }, async () => {
    while (waiting.length > 0) await waiting.shift()();
  }),
);

if (only.length === 0) {
  const tab = await browser.newPage();
  await tab.goto(at("empty"));
  const wrong = await tab.evaluate((source) => {
    (0, eval)(source);
    const isWrong = (selector) => {
      try {
        return void document.querySelector(selector);
      } catch {
        return selector;
      }
    };
    return JSON.parse(cookieRules.rules).flatMap(([host, buttons, banners]) => [host || "*", buttons, banners].map(isWrong)).filter(Boolean);
  }, rules);
  report("WebKit takes every selector", wrong.join(" | ") || "yes", "yes");
}

console.log(`${passed} passed, ${failed} failed`);
await browser.close();
server.close();
if (failed > 0) process.exit(1);
