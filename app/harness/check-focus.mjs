// jsdom can't show where WebKit really puts focus, or what a held key does there. Run with: pnpm check:focus
import { fileURLToPath } from "node:url";
import { webkit } from "playwright-core";
import { createServer } from "vite";

const configFile = fileURLToPath(new URL("vite.config.ts", import.meta.url));
const server = await createServer({ configFile, logLevel: "error", server: { port: 0, strictPort: false } });
await server.listen();
const { port } = server.httpServer.address();
const browser = await webkit.launch();
let failed = 0;

const focusedName = () => {
  if (document.querySelector("[role=menu]")) return "an open menu";
  if (document.documentElement.dataset.opened) return "an app that was opened";
  const focused = document.activeElement;
  if (focused === document.body) return "nothing";
  return focused.getAttribute("aria-label") ?? focused.labels?.[0]?.innerText ?? focused.innerText.trim();
};

async function check(what, scene, expected, steps, { viewport = { width: 1000, height: 680 }, read = focusedName } = {}) {
  const page = await browser.newPage({ locale: "en-US", viewport });
  await page.goto(`http://127.0.0.1:${port}/?${scene}`);
  await page.locator(".page").waitFor();
  const button = (name) => page.getByRole("button", { name, exact: true });
  const settings = async (name) => {
    await button(`Options for ${name}`).click();
    await page.getByRole("menuitem", { name: "Settings…" }).click();
  };
  await steps({ page, button, settings, press: (key) => page.keyboard.press(key) });
  await page.waitForTimeout(700);
  const found = await page.evaluate(read);
  const isRight = found === expected;
  if (!isRight) failed += 1;
  console.log(`${isRight ? "ok  " : "FAIL"} ${what}: ${found}${isRight ? "" : `, not ${expected}`}`);
  await page.close();
}

// Long enough for a button to take a press as meant for what it does now.
const settle = 600;

await check("first app made with Return", "scene=0", "Gmail", async ({ page, button, press }) => {
  await button("Gmail").click();
  await page.waitForTimeout(settle);
  await press("Enter");
});
await check("app made with a click", "scene=4", "Example Site", async ({ page, button, press }) => {
  await button("New app").click();
  await page.keyboard.type("example.com");
  await press("Enter");
  await page.waitForTimeout(settle);
  await button("Make app").click();
});
await check("settings saved with Return", "scene=4", "Options for Mail", async ({ page, settings, press }) => {
  await settings("Gmail");
  await page.getByLabel("Name").fill("Mail");
  await page.waitForTimeout(settle);
  await press("Enter");
});
await check("settings left with Escape", "scene=4", "Options for Gmail", async ({ settings, press }) => {
  await settings("Gmail");
  await press("Escape");
});
await check("changes discarded", "scene=4", "Options for Gmail", async ({ page, button, settings }) => {
  await settings("Gmail");
  await page.getByLabel("Name").fill("Mail");
  await page.keyboard.press("Escape");
  await button("Discard").click();
});
await check("changes kept", "scene=4", "Name", async ({ page, settings, press }) => {
  await settings("Gmail");
  await page.getByLabel("Name").fill("Mail");
  await press("Escape");
  await press("Enter");
});
await check("data cleared", "scene=4", "Clear data…", async ({ button, settings }) => {
  await settings("Gmail");
  await button("Clear data…").click();
  await button("Clear data").click();
});
await check("app deleted from its settings", "scene=4", "Docs", async ({ button, settings }) => {
  await settings("Gmail");
  await button("Delete app…").click();
  await button("Delete").click();
});
await check("app deleted from the menu", "scene=4", "Docs", async ({ page, button }) => {
  await button("Options for Gmail").click();
  await page.getByRole("menuitem", { name: "Delete…" }).click();
  await button("Delete").click();
});
await check("app repaired", "scene=problems", "Work Docs", async ({ page, button }) => {
  await button("Work Docs Not found").click();
  await button("Repair").click();
});
// A key that is down and pressed again repeats, as one that is held does.
const hold = async (page) => {
  for (let time = 0; time < 40; time += 1) {
    await page.keyboard.down("Enter");
    await page.waitForTimeout(30);
  }
};
await check("Return held on Make app", "scene=4&late=0", "Example Site", async ({ page, button, press }) => {
  await button("New app").click();
  await page.keyboard.type("example.com");
  await press("Enter");
  await page.waitForTimeout(settle);
  await button("Make app").focus();
  await hold(page);
});
await check("Return held on Save", "scene=4", "Options for Mail", async ({ page, button, settings }) => {
  await settings("Gmail");
  await page.getByLabel("Name").fill("Mail");
  await page.waitForTimeout(settle);
  await button("Save").focus();
  await hold(page);
});
await check("System Settings opened", "scene=refused", "Open System Settings for notifications", async ({ page, settings, press }) => {
  await settings("Gmail");
  await page.getByRole("switch", { name: "Notifications" }).focus();
  await press("Tab");
  await press("Enter");
});
await check("focus kept when macOS allows notifications", "scene=refused", "Notifications", async ({ page, settings, press }) => {
  await settings("Gmail");
  await page.getByRole("switch", { name: "Notifications" }).focus();
  await press("Tab");
  await page.evaluate(() => window.changeScene("on"));
  await page.getByRole("button", { name: "Open System Settings for notifications" }).waitFor({ state: "detached" });
});
// The focus ring stands 5 px out from its control.
const noteCutOff = () => {
  const focused = document.activeElement;
  const box = focused.closest(".sheet-body")?.getBoundingClientRect();
  if (!box) return;
  const { top, bottom } = focused.getBoundingClientRect();
  if (top - box.top < 5 || box.bottom - bottom < 5) {
    const name = focused.getAttribute("aria-label") ?? focused.labels?.[0]?.innerText ?? focused.innerText;
    window.cutOff = [...(window.cutOff ?? []), `${name} ${Math.round(top - box.top)}/${Math.round(box.bottom - bottom)}`];
  }
};
for (const [size, scene] of [["", "scene=refused"], [" with large text", "scene=refused&text=200"]]) {
  const read = () => [...new Set(window.cutOff)].join(", ") || "none";
  await check(`controls cut off in a small window${size}`, scene, "none", async ({ page, settings, press }) => {
    await settings("Gmail");
    await page.getByText("12.4 MB").waitFor();
    for (const key of ["Tab", "Shift+Tab"]) {
      for (let at = 0; at < 9; at += 1) {
        await press(key);
        await page.waitForTimeout(150);
        await page.evaluate(noteCutOff);
      }
    }
  }, { viewport: { width: 720, height: 520 }, read });
}
await check("icon picked", "scene=4", "Change icon", async ({ button, settings, press }) => {
  await settings("Gmail");
  await button("Change icon").click();
  await button("Back").waitFor();
  await press("Escape");
});

await browser.close();
await server.close();
process.exit(failed ? 1 : 0);
