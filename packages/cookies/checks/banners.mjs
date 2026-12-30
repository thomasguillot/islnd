// What the script does with banners, in WebKit without a window. That a page can't see or reach it
// only shows in a made app: scripts/check-app.sh cookies.
import { readFileSync } from "node:fs";
import { createServer } from "node:http";
import { webkit } from "playwright-core";

const read = (path) => readFileSync(new URL(`../../../runtime/${path}`, import.meta.url), "utf8");
const page = read("tests/fixtures/cookies.html");
const rules = read("cookies/page-rules.js");
const script = read("cookies/reject.js").replace('"__SIGN_IN__"', '"id.localhost","127.0.0.1/sign-in"');

const sent = [];
const server = createServer(({ method, url }, answer) => {
  if (method === "POST" || url === "/two") sent.push(url);
  answer.setHeader("Content-Type", "text/html");
  answer.end(url.includes("?") ? page : "");
}).listen(0, "127.0.0.1");
await new Promise((resolve) => server.once("listening", resolve));
const { port } = server.address();
const home = `http://127.0.0.1:${port}`;

const browser = await webkit.launch({ headless: true });
let failed = 0;

/** Opens a page and says what its banners were answered with once `wanted` is there, or after a while. */
async function answer(address, { wanted, wait = 4000, isOn = true }) {
  const context = await browser.newContext();
  if (isOn) await context.addInitScript(`if (top === window) {${rules}}\n${script}`);
  const tab = await context.newPage();
  await tab.goto(address);
  const until = Date.now() + (wanted.endsWith("waiting") ? wait : 15_000);
  let title = "";
  while (Date.now() < until && (wanted.endsWith("waiting") || title !== wanted)) {
    await tab.waitForTimeout(100);
    title = await tab.title();
    if (wanted.endsWith("waiting") && title !== wanted) break;
  }
  // Whatever comes after the answer counts as well.
  await tab.waitForTimeout(700);
  title = await tab.title();
  await context.close();
  return title;
}

async function check(name, address, wanted, more = {}) {
  const seen = await answer(address, { wanted, ...more });
  const isRight = seen === wanted && sent.length === 0;
  if (!isRight) failed++;
  console.log(`${isRight ? "ok     " : "FAILED "} ${name}: ${seen}${sent.length > 0 ? `, asked for ${sent}` : ""}`);
}

const at = (kind) => `${home}/cookies?${kind}`;
await Promise.all([
  check("a banner is rejected", at("page"), "page: rejected"),
  check("so is one that comes later", at("late"), "late: rejected"),
  check("and one in a frame of another site", at("frame"), "frame: frame-rejected"),
  check("choices are turned off, then saved", at("choices"), "choices: opened ads-off saved"),
  check("without the script, nothing happens", at("page"), "page: waiting", { isOn: false }),
  check("a banner that only accepts stays", at("only"), "only: waiting", { wait: 14_000 }),
  check("so does one that only says OK", at("notice"), "notice: waiting", { wait: 14_000 }),
  check("and one that isn't known", at("unknown"), "unknown: waiting", { wait: 8000 }),
  check("a button that says it accepts isn't pressed", at("lie"), "lie: waiting", { wait: 8000 }),
  check("a rule can reach into a frame of the page", at("further"), "further: opened"),
  check("where a button that accepts isn't pressed either", at("inside"), "inside: waiting", { wait: 8000 }),
  check("nor is a link to another page", at("link"), "link: waiting", { wait: 8000 }),
  check("nor a form for another site", at("form"), "form: waiting", { wait: 8000 }),
  check("nor a field for files", at("file"), "file: waiting", { wait: 8000 }),
  check("a banner that breaks the script hears nothing of it", at("broken"), "broken: waiting", { wait: 8000 }),
  check("nor does a page that does", at("replaced"), "replaced: waiting", { wait: 8000 }),
  check("a page that loads again each time isn't answered for good", at("again"), "again: 4", { wait: 15_000 }),
  check("nothing happens where people sign in", at("page").replace("127.0.0.1", "id.localhost"), "page: waiting"),
  check("nor under such a path", `${home}/sign-in?page`, "page: waiting"),
]);

await browser.close();
server.close();
if (failed > 0) process.exit(1);
