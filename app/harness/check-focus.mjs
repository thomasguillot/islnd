// jsdom can't show where WebKit really puts focus, what a held key does there, or what the glass draws. Run with: pnpm check:focus, and part of a name to run only those.
import { fileURLToPath } from "node:url";
import { webkit } from "playwright-core";
import { createServer } from "vite";

const configFile = fileURLToPath(new URL("vite.config.ts", import.meta.url));
const server = await createServer({ configFile, logLevel: "error", server: { port: 0, strictPort: false } });
await server.listen();
const { port } = server.httpServer.address();
const browser = await webkit.launch();
const wanted = process.argv[2] ?? "";
let failed = 0;

const focusedName = () => {
  if (document.querySelector("[role=menu]")) return "an open menu";
  if (document.documentElement.dataset.opened) return "an app that was opened";
  const focused = document.activeElement;
  if (focused === document.body) return "nothing";
  return focused.getAttribute("aria-label") ?? focused.labels?.[0]?.innerText ?? focused.innerText.trim();
};

async function check(what, scene, expected, steps, { viewport = { width: 1000, height: 680 }, read = focusedName } = {}) {
  if (!what.includes(wanted)) return;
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
  const sheet = focused.closest("[role=dialog]").getBoundingClientRect();
  if (top - box.top < 5 || Math.min(box.bottom, sheet.bottom) - bottom < 5) {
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
const pickIcon = async ({ page, button, settings }) => {
  await settings("Gmail");
  await button("Change icon").click();
  await page.getByRole("dialog", { name: "Change icon" }).waitFor();
  await page.waitForTimeout(settle);
};
await check("icon sheet opened", "scene=4", "Site", pickIcon);
await check("icon sheet opened again", "scene=4", "Site", async (tools) => {
  await pickIcon(tools);
  await tools.press("Escape");
  await tools.page.waitForTimeout(settle);
  await tools.button("Change icon").click();
});
await check("icon sheet left with Escape", "scene=4", "Change icon", async (tools) => {
  await pickIcon(tools);
  await tools.press("Escape");
});
await check("icon sheet left with Cancel", "scene=4", "Change icon", async (tools) => {
  await pickIcon(tools);
  await tools.page.getByRole("dialog", { name: "Change icon" }).getByRole("button", { name: "Cancel" }).click();
});
await check("icon saved with Return", "scene=4", "Change icon", async (tools) => {
  await pickIcon(tools);
  await tools.page.getByRole("radio", { name: "Letter", exact: true }).click();
  await tools.page.getByLabel("Letter", { exact: true }).last().focus();
  await tools.press("Enter");
});
await check("both sheets left with Escape", "scene=4", "Options for Gmail", async (tools) => {
  await pickIcon(tools);
  await tools.press("Escape");
  await tools.page.waitForTimeout(settle);
  await tools.press("Escape");
});
for (const name of ["Cancel", "Save"]) {
  await check(`${name} of the icon sheet pressed twice, then once more`, "scene=4", "Settings for Gmail, then nothing", async (tools) => {
    await pickIcon(tools);
    const { page } = tools;
    const button = page.getByRole("dialog", { name: "Change icon" }).getByRole("button", { name });
    const { x, y, width, height } = await button.boundingBox();
    // Low enough to be on the settings' own button as well, which lies a little further down.
    const at = [x + width / 2, y + height - 8];
    const note = () => page.evaluate(() => {
      const open = [...document.querySelectorAll("[role=dialog]:not([inert])")].map((sheet) => sheet.getAttribute("aria-label"));
      window.sheets = [...(window.sheets ?? []), open.join(" and ") || "nothing"];
    });
    await page.mouse.dblclick(...at, { delay: 40 });
    await page.waitForTimeout(settle);
    await note();
    await page.mouse.click(...at);
    await page.waitForTimeout(settle);
    await note();
  }, { read: () => window.sheets.join(", then ") });
}
await check("focus stays in the icon sheet", "scene=4", "none outside", async (tools) => {
  await pickIcon(tools);
  await tools.page.evaluate(() => {
    window.outside = [];
    document.addEventListener("focusin", ({ target }) => {
      const sheet = target.closest("[role=dialog]")?.getAttribute("aria-label");
      if (sheet !== "Change icon") window.outside.push(sheet ?? target.tagName);
    });
  });
  for (let at = 0; at < 8; at += 1) await tools.press("Tab");
}, { read: () => window.outside.join(", ") || "none outside" });

await check("icon under the pressed glass", "scene=4", "still there", async (tools) => {
  await pickIcon(tools);
  const { page } = tools;
  const { x, y, width, height } = await page.getByTestId("kind-letter").boundingBox();
  await page.mouse.move(x + width / 2, y + height / 2);
  await page.mouse.down();
  await page.waitForTimeout(settle);
  const picture = await page.screenshot({ clip: { x, y, width, height } });
  await page.evaluate(async (data) => {
    const image = new Image();
    image.src = `data:image/png;base64,${data}`;
    await image.decode();
    const canvas = document.createElement("canvas");
    [canvas.width, canvas.height] = [image.width, image.height];
    const context = canvas.getContext("2d");
    context.drawImage(image, 0, 0);
    const pixels = context.getImageData(0, 0, image.width, image.height).data;
    let colored = 0;
    for (let at = 0; at < pixels.length; at += 4) colored += Math.max(...pixels.slice(at, at + 3)) - Math.min(...pixels.slice(at, at + 3)) > 60;
    window.isIconThere = document.querySelector("[data-glass-moving], [data-glass-traveling]") && colored > pixels.length / 16;
  }, picture.toString("base64"));
}, { read: () => (window.isIconThere ? "still there" : "gone") });

const openHelp = async ({ page, button }) => {
  await button("Help").click();
  await page.getByRole("dialog", { name: "Help" }).waitFor();
  await page.waitForTimeout(settle);
};
await check("help opened", "scene=4", "How do I make an app?", openHelp);
await check("help left with Escape", "scene=4", "Help", async (tools) => {
  await openHelp(tools);
  await tools.press("Escape");
});
await check("help left with Close", "scene=4", "Help", async (tools) => {
  await openHelp(tools);
  await tools.button("Close").click();
});
await check("help from the menu bar with nothing focused", "scene=4", "nothing", async ({ page, press }) => {
  await page.evaluate(() => window.askForHelp());
  await page.getByRole("dialog", { name: "Help" }).waitFor();
  await press("Escape");
});
await check("help from the menu bar while an app's menu is open", "scene=4", "Options for Gmail", async ({ page, button, press }) => {
  await button("Options for Gmail").click();
  await page.evaluate(() => window.askForHelp());
  await page.getByRole("dialog", { name: "Help" }).waitFor();
  await page.waitForTimeout(settle);
  await press("Escape");
});
for (const [what, open, sheets] of [
  ["settings", ({ settings }) => settings("Gmail"), "Settings for Gmail"],
  ["the icon sheet", (tools) => pickIcon(tools), "Settings for Gmail and Change icon"],
]) {
  await check(`help on top of ${what}, left with Escape`, "scene=4", `${sheets}, focus back`, async (tools) => {
    await open(tools);
    const { page, press } = tools;
    await page.evaluate(() => (window.focusedBefore = document.activeElement));
    await page.evaluate(() => window.askForHelp());
    await page.locator(".is-help").waitFor();
    await page.waitForTimeout(settle);
    await press("Escape");
  }, {
    read: () => {
      const open = [...document.querySelectorAll("[role=dialog]")].map((sheet) => sheet.getAttribute("aria-label") ?? "Help");
      return `${open.join(" and ")}, focus ${document.activeElement === window.focusedBefore ? "back" : "lost"}`;
    },
  });
}
await check("answers opened with Return and Space, and copied", "scene=4", "2 open, answer selected", async (tools) => {
  await openHelp(tools);
  const { page, press } = tools;
  await press("Enter");
  await press("Tab");
  await press("Space");
  const { x, y, height } = await page.locator("details[open] p").first().boundingBox();
  await page.mouse.move(x + 1, y + 6);
  await page.mouse.down();
  await page.mouse.move(x + 200, y + height / 2, { steps: 4 });
  await page.mouse.up();
}, {
  read: () => `${document.querySelectorAll("details[open]").length} open, answer ${String(getSelection()).startsWith("Click New app") ? "selected" : "not selected"}`,
});
for (const [size, scene] of [["", "scene=4"], [" with large text", "scene=4&text=200"]]) {
  await check(`help gone through with Tab in a small window${size}`, scene, "all in sight, then Close", async (tools) => {
    await openHelp(tools);
    const { page, press } = tools;
    await page.evaluate(() => (window.unseen = []));
    const count = await page.locator("summary").count();
    for (let at = 0; at < count; at += 1) {
      await press("Tab");
      await page.waitForTimeout(80);
      await page.evaluate(() => {
        const { top, bottom } = document.activeElement.getBoundingClientRect();
        const view = document.activeElement.closest(".sheet-all")?.getBoundingClientRect() ?? { top: 0, bottom: innerHeight };
        if (top < view.top || bottom > view.bottom) window.unseen.push(document.activeElement.innerText);
      });
    }
  }, {
    viewport: { width: 720, height: 520 },
    read: () => `${window.unseen.join(", ") || "all in sight"}, then ${document.activeElement.innerText.trim()}`,
  });
}
await check("the title bar beside the help button", "scene=4", "drags the window", async () => undefined, {
  read: () => {
    const { left, top, height } = document.querySelector(".help-button").getBoundingClientRect();
    const beside = document.elementFromPoint(left - 4, top + height / 2);
    const isApart = !document.querySelector(".help-button").hasAttribute("data-tauri-drag-region");
    return beside.hasAttribute("data-tauri-drag-region") && isApart ? "drags the window" : "is taken";
  },
});

await check("menu left with Tab", "scene=4", "Options for Gmail", async ({ page, button, press }) => {
  await button("Options for Gmail").focus();
  await press("Enter");
  await page.getByRole("menuitem", { name: "Open" }).waitFor();
  await press("Tab");
  await page.getByRole("menu").waitFor({ state: "detached" });
});
const partsInReach = () => {
  const body = document.querySelector(".sheet-body").getBoundingClientRect();
  const isIn = (selector, view) => {
    const { top, bottom } = document.querySelector(selector).getBoundingClientRect();
    return top >= view.top - 1 && bottom <= view.bottom + 1;
  };
  const faults = [
    isIn("[role=dialog] [type=submit]", { top: 0, bottom: innerHeight }) ? "" : "Make app",
    isIn("[role=combobox]", body) ? "" : "the address",
    isIn("[role=option][aria-selected=true]", body) ? "" : "the suggestion",
  ];
  return faults.filter(Boolean).join(", ") || "all in reach";
};
for (const [size, scene] of [["", "scene=4"], [" with large text", "scene=4&text=200"]]) {
  for (const key of ["ArrowDown", "ArrowUp"]) {
    await check(`suggestion marked with ${key} in a small window${size}`, scene, "all in reach", async ({ page, button, press }) => {
      await button("New app").click();
      await page.keyboard.type("goo");
      await press(key);
    }, { viewport: { width: 720, height: 520 }, read: partsInReach });
  }
}
await check("New app opened", "scene=4", "Address", async ({ button }) => button("New app").click());
await check("suggestions left with Escape", "scene=4", "Address", async ({ page, button, press }) => {
  await button("New app").click();
  await page.keyboard.type("goo");
  await press("Escape");
});
await check("suggestion taken with a click", "scene=4", "Address", async ({ page, button }) => {
  await button("New app").click();
  await page.keyboard.type("figm");
  await page.getByRole("option", { name: /Figma/ }).click();
});
await check("suggestion over a switch pressed twice", "scene=4", "true true true true false false", async ({ page, button }) => {
  await button("New app").click();
  await page.waitForTimeout(settle);
  await page.keyboard.type("goo");
  const target = await page.getByRole("switch", { name: "Tabs" }).boundingBox();
  await page.mouse.dblclick(target.x + target.width / 2, target.y + target.height / 2, { delay: 30 });
}, { read: () => [...document.querySelectorAll("[role=switch]")].map((one) => one.getAttribute("aria-checked")).join(" ") });
await check("Return held in the address", "scene=4&late=0", "Address", async ({ page, button }) => {
  await button("New app").click();
  await page.keyboard.type("example.com");
  await hold(page);
});
await check("Make app without an address", "scene=4", "Address", async ({ page, button }) => {
  await button("New app").click();
  await page.waitForTimeout(settle);
  await button("Make app").click();
});
await check("app made right after typing", "scene=4&late=900", "Example Site", async ({ page, button }) => {
  await button("New app").click();
  await page.keyboard.type("example.com");
  await page.waitForTimeout(settle);
  await button("Make app").click();
  await page.getByRole("dialog").waitFor({ state: "detached" });
});
const focusAndLookUps = () => {
  const focused = document.activeElement;
  return `${focused.labels?.[0]?.innerText ?? focused.innerText.trim()}, asked ${document.documentElement.dataset.asked ?? "no site"}`;
};
await check("an address left with a click on Cancel, then kept", "scene=4&late=0", "Address, asked no site", async ({ page, button }) => {
  await button("New app").click();
  await page.waitForTimeout(settle);
  await page.keyboard.type("example.com");
  await button("Cancel").click();
  await page.waitForTimeout(settle);
  await button("Keep editing").click();
}, { read: focusAndLookUps });
await check("an address left with a click elsewhere", "scene=4&late=0", "Name, asked example.com", async ({ page, button }) => {
  await button("New app").click();
  await page.waitForTimeout(settle);
  await page.keyboard.type("example.com");
  await page.getByLabel("Name", { exact: true }).click();
}, { read: focusAndLookUps });
for (const text of [100, 150, 200]) {
  await check(`what is wrong with the address, with text at ${text}%`, `scene=4&text=${text}`, "clear of Name", async ({ page, button, press }) => {
    await button("New app").click();
    await page.waitForTimeout(settle);
    await page.keyboard.type("two words");
    await press("Enter");
    await page.getByRole("alert").waitFor();
  }, {
    viewport: { width: 720, height: 520 },
    read: () => {
      const { bottom } = document.querySelector(".address [role=alert]").getBoundingClientRect();
      const name = [...document.querySelectorAll("[role=dialog] label")].find((label) => label.innerText === "Name");
      const gap = name.getBoundingClientRect().top - bottom;
      return gap >= 12 ? "clear of Name" : `${Math.round(gap)} px from Name`;
    },
  });
}
await check("making called off with Escape", "scene=4&late=60000", "the sheet, ready again", async ({ page, button, press }) => {
  await button("New app").click();
  await page.keyboard.type("example.com");
  await page.waitForTimeout(settle);
  await button("Make app").click();
  await button("Making…").waitFor();
  await press("Escape");
}, {
  read: () => {
    const sheets = [...document.querySelectorAll("[role=dialog]")].map((sheet) => sheet.getAttribute("aria-label")).join();
    const isBusy = document.querySelector("[type=submit]")?.getAttribute("aria-disabled") !== "false";
    return sheets === "New app" && !isBusy ? "the sheet, ready again" : `${sheets || "no sheet"}, ${isBusy ? "busy" : "ready"}`;
  },
});
for (const viewport of [{ width: 1000, height: 680 }, { width: 720, height: 520 }]) {
  for (const [what, query, address] of [
    ["found", "", "example.com"],
    ["not reached", "&site=away", "example.com"],
    ["refused", "", "two words"],
    ["suggested", "", "figm"],
  ]) {
    await check(`nothing moves when a site is ${what}, at ${viewport.width}`, `scene=4${query}`, "each in one place", async ({ page, button, press }) => {
      await page.emulateMedia({ reducedMotion: "reduce" });
      await button("New app").click();
      await page.waitForTimeout(settle);
      await page.evaluate(() => {
        window.placesOf = () => [...document.querySelectorAll("[role=dialog], [role=dialog] :is(.app-icon, label, input, .switch-line, .actions)")]
          .map((element) => {
            const { top, left, width, height } = element.getBoundingClientRect();
            return `${element.getAttribute("aria-label") ?? (element.innerText.split("\n")[0] || element.type || element.className)} ${[top, left, width, height].map(Math.round)}`;
          });
        window.before = window.placesOf();
      });
      await page.keyboard.type(address);
      await press("Enter");
    }, {
      viewport,
      read: () => window.placesOf().filter((place, at) => place !== window.before[at]).join("; ") || "each in one place",
    });
  }
}
await check("Reduce transparency while a sheet is open", "scene=4", "false true false", async ({ page, settings }) => {
  await settings("Gmail");
  await page.evaluate(() => {
    const isSolid = () => document.documentElement.hasAttribute("data-solid");
    window.states = [isSolid()];
    for (const isReduced of [true, false]) {
      window.changeTransparency(isReduced);
      window.states.push(isSolid());
    }
  });
}, { read: () => window.states.join(" ") });
// The menu grows from where the pointer is, but never out of the window.
for (const [corner, x, y] of [["bottom right", 996, 676], ["top left", 4, 60]]) {
  const read = () => {
    const { left, top, right, bottom } = document.querySelector("[role=menu]").getBoundingClientRect();
    return left >= 0 && top >= 0 && right <= innerWidth && bottom <= innerHeight ? "inside" : `${left} ${top} ${right} ${bottom}`;
  };
  await check(`menu at the ${corner}`, "scene=30", "inside", async ({ page }) => {
    const target = page.locator("[data-app]").nth(corner === "top left" ? 0 : 7);
    await target.dispatchEvent("contextmenu", { clientX: x, clientY: y, bubbles: true });
    await page.getByRole("menuitem", { name: "Delete…" }).waitFor();
  }, { read });
}
await check("Shift+Tab from the first field of a sheet", "scene=4", "Save", async ({ settings, press }) => {
  await settings("Gmail");
  await press("Shift+Tab");
  await press("Shift+Tab");
});
// Every frame from the press on is compared with the last one.
const noteFrames = () => {
  const seen = new Set();
  window.frames = seen;
  const note = () => {
    for (const element of document.querySelectorAll("[role=dialog], [role=menu], [role=dialog] button")) {
      const { left, top, width, height } = element.getBoundingClientRect();
      const { opacity, scale, translate } = getComputedStyle(element);
      const sheet = element.matches("button") ? element.closest("[role=dialog]").getAttribute("aria-label") : "sheet";
      seen.add(`${sheet}: ${element.getAttribute("aria-label") ?? element.labels?.[0]?.innerText ?? element.innerText} ${[left, top, width, height].map(Math.round)} ${opacity} ${scale} ${translate}`);
    }
    requestAnimationFrame(note);
  };
  note();
};
await check("sheet and switch with Reduce motion", "scene=4", "each in one place", async ({ page, button, settings }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.evaluate(noteFrames);
  await settings("Gmail");
  await page.getByRole("switch", { name: "Tabs" }).click();
  await button("Change icon").click();
  await page.getByRole("dialog", { name: "Change icon" }).waitFor();
}, {
  read: () => {
    const places = {};
    for (const frame of window.frames) {
      const name = frame.replace(/ \S+ \S+ \S+ \S+$/, "");
      places[name] = (places[name] ?? 0) + 1;
    }
    const moved = Object.entries(places).filter(([, count]) => count > 1).map(([name]) => name);
    return moved.length ? `moved: ${moved.join(", ")}` : "each in one place";
  },
});

const toCustom = async (tools, kind) => {
  const { page, button, settings } = tools;
  await settings("Calendar");
  await button("Change icon").click();
  await page.getByRole("dialog", { name: "Change icon" }).waitFor();
  await page.waitForTimeout(settle);
  await page.getByRole("radio", { name: kind, exact: true }).click();
  await page.getByRole("radio", { name: "Custom", exact: true }).click();
  await page.getByRole("textbox", { name: "Hex color" }).waitFor();
  await page.waitForTimeout(settle);
};
const sizes = [{ width: 1000, height: 680 }, { width: 720, height: 520 }];
// What is wrong with the hex field shows as focus leaves it, which is as a press begins elsewhere.
for (const kind of ["Symbol", "Letter"]) {
  for (const viewport of sizes) {
    const read = () => {
      const red = document.querySelector('[role=dialog] input[aria-label="Red"]');
      const { moved, faults } = window.noted;
      return `${red.checked ? "Red chosen" : "press lost"}, ${moved ? `moved ${moved}` : "nothing moved"}, note ${faults || "in sight and clear"}`;
    };
    await check(`swatch pressed after a bad hex, ${kind} at ${viewport.width}`, "scene=4", "Red chosen, nothing moved, note in sight and clear", async (tools) => {
      const { page } = tools;
      await toCustom(tools, kind);
      await page.getByRole("textbox", { name: "Hex color" }).fill("#12");
      await page.waitForTimeout(settle);
      const red = page.getByRole("radio", { name: "Red", exact: true });
      const before = await red.boundingBox();
      await page.mouse.move(before.x + before.width / 2, before.y + before.height / 2);
      await page.mouse.down();
      await page.getByRole("alert").waitFor();
      const after = await red.boundingBox();
      await page.evaluate((moved) => {
        const sheet = [...document.querySelectorAll("[role=dialog]")].at(-1);
        const boxOf = (element) => element.getBoundingClientRect();
        const note = sheet.querySelector("[role=alert]");
        const own = boxOf(note);
        const body = boxOf(sheet.querySelector(".picker-body"));
        const overlaps = [...sheet.querySelectorAll(".actions, input, .color-area, .symbols, .label")].filter((element) => {
          const other = boxOf(element);
          if (element.matches(".for-screen-readers")) return false;
          return own.left < other.right && other.left < own.right && own.top < other.bottom && other.top < own.bottom;
        });
        const faults = [
          own.top < body.top || own.bottom > Math.min(body.bottom, innerHeight) ? "out of sight" : "",
          ...overlaps.map((element) => `over ${element.getAttribute("aria-label") ?? element.className}`),
        ];
        window.noted = { moved, faults: faults.filter(Boolean).join(", ") };
      }, Math.round(after.y - before.y));
      await page.mouse.up();
    }, { viewport, read });
  }
}
for (const [size, scene] of [["", "scene=4"], [" with large text", "scene=4&text=130"]]) {
  await check(`symbols, picker and footer in a small window${size}`, scene, "all usable", async (tools) => {
    const { page } = tools;
    await toCustom(tools, "Symbol");
    await page.evaluate(async () => {
      const sheet = [...document.querySelectorAll("[role=dialog]")].at(-1);
      const body = sheet.querySelector(".picker-body");
      const footer = sheet.querySelector(".actions").getBoundingClientRect();
      const faults = [];
      if (footer.bottom > innerHeight) faults.push("footer cut off");
      const choices = sheet.querySelector(".picker-choices").getBoundingClientRect();
      for (const part of [".glass-choice", ".colors", ".custom-color"]) {
        const element = sheet.querySelector(part);
        const past = Math.max(element.getBoundingClientRect().right, element.lastElementChild.getBoundingClientRect().right) - choices.right;
        if (past > 1) faults.push(`${part} ${Math.round(past)} past the side`);
      }
      const { height } = sheet.querySelector(".symbols").getBoundingClientRect();
      if (height < 80) faults.push(`symbols ${Math.round(height)} high`);
      for (const part of [".symbols", ".colors", ".color-area", ".hue", ".glass-field:has([aria-label='Hex color'])"]) {
        const element = sheet.querySelector(part);
        element.scrollIntoView({ block: "nearest" });
        const { top, bottom } = element.getBoundingClientRect();
        const view = body.getBoundingClientRect();
        if (top < view.top - 1 || bottom > view.bottom + 1 || bottom > footer.top) faults.push(`${part} out of reach`);
      }
      if (sheet.querySelector(".actions").getBoundingClientRect().top !== footer.top) faults.push("footer moved");
      window.usable = faults.join(", ") || "all usable";
    });
  }, { viewport: sizes[1], read: () => window.usable });
}
await check("custom color brought into sight when chosen", "scene=4", "in sight", async (tools) => {
  await toCustom(tools, "Symbol");
}, {
  viewport: sizes[1],
  read: () => {
    const sheet = [...document.querySelectorAll("[role=dialog]")].at(-1);
    const { bottom } = sheet.querySelector(".custom-color").getBoundingClientRect();
    const view = sheet.querySelector(".picker-body").getBoundingClientRect();
    return bottom <= view.bottom + 1 ? "in sight" : `${Math.round(bottom - view.bottom)} below`;
  },
});
const reopened = () => document.querySelector('[role=dialog] input[aria-label="Hex color"]')?.value ?? "not shown";
for (const [what, finish] of [
  ["three digits and Return save", ({ press }) => press("Enter")],
  ["three digits and Save", ({ page }) => page.getByRole("dialog", { name: "Change icon" }).getByRole("button", { name: "Save" }).click()],
]) {
  await check(what, "scene=4", "#00ff00", async (tools) => {
    const { page, button } = tools;
    await toCustom(tools, "Letter");
    await page.getByRole("textbox", { name: "Hex color" }).fill("#0f0");
    await finish(tools);
    await page.getByRole("dialog", { name: "Change icon" }).waitFor({ state: "detached" });
    await button("Change icon").click();
    await page.getByRole("textbox", { name: "Hex color" }).waitFor();
  }, { read: reopened });
}
await check("Save with no color in the hex field", "scene=4", "Hex color", async (tools) => {
  const { page } = tools;
  await toCustom(tools, "Letter");
  await page.getByRole("textbox", { name: "Hex color" }).fill("#00ff00");
  await page.getByRole("textbox", { name: "Hex color" }).fill("#3366c");
  await page.getByRole("dialog", { name: "Change icon" }).getByRole("button", { name: "Save" }).click();
  await page.getByRole("alert").waitFor();
});
await check("what is wrong with the hex field after Save in a small window", "scene=4", "in sight", async (tools) => {
  const { page } = tools;
  await toCustom(tools, "Letter");
  await page.getByRole("textbox", { name: "Hex color" }).fill("#3366c");
  await page.getByRole("textbox", { name: "Hex color" }).blur();
  await page.evaluate(() => document.querySelector(".picker-body").scrollTo(0, 0));
  await page.getByRole("dialog", { name: "Change icon" }).getByRole("button", { name: "Save" }).click();
}, {
  viewport: sizes[1],
  read: () => {
    const sheet = [...document.querySelectorAll("[role=dialog]")].at(-1);
    const { bottom } = sheet.querySelector("[role=alert]").getBoundingClientRect();
    const past = bottom - sheet.querySelector(".picker-body").getBoundingClientRect().bottom;
    return past <= 1 ? "in sight" : `${Math.round(past)} below`;
  },
});

await check("settings that an app asked for", "scene=open", "Name in Settings for Work Gmail, then Work Gmail", async ({ page, press }) => {
  await page.evaluate(() => window.askForSettings("app-0"));
  await page.getByRole("dialog").waitFor();
  await page.waitForTimeout(settle);
  await page.evaluate(() => {
    const focused = document.activeElement;
    window.first = `${focused.labels?.[0]?.innerText} in ${focused.closest("[role=dialog]")?.ariaLabel}`;
  });
  await press("Escape");
}, { read: () => `${window.first}, then ${document.activeElement === document.body ? "nothing" : document.activeElement.innerText.trim()}` });
for (const [what, viewport] of [["scrolls", { width: 1000, height: 760 }], ["fits", { width: 1000, height: 1400 }]]) {
  await check(`button that got a longer name, in a sheet that ${what}`, "scene=open&solid", "Quit and save, whole and in sight", async ({ page, settings }) => {
    await settings("Work Gmail");
    await page.waitForTimeout(settle);
    await page.getByLabel("Name").fill("Mail");
    await page.getByRole("button", { name: "Quit and save", exact: true }).waitFor();
    await page.evaluate(() => {
      const letters = [...document.querySelectorAll(".is-app .is-main [data-glass-letter]")];
      window.faintest = Math.min(1, ...letters.map((letter) => Number(getComputedStyle(letter).opacity)));
    });
  }, {
    viewport,
    read: () => {
      const button = document.querySelector(".is-app .is-main");
      const canvas = button.querySelector("canvas");
      const [host, drawn] = [button.getBoundingClientRect(), canvas.getBoundingClientRect()];
      const scale = canvas.width / drawn.width;
      const top = Math.round((host.top + 4 - drawn.top) * scale);
      const holes = [0.25, 0.5, 0.75].filter((part) => {
        const left = Math.round((host.left + host.width * part - drawn.left) * scale);
        return canvas.getContext("2d").getImageData(left, top, 1, 1).data[3] < 250;
      });
      const name = button.querySelector(".sr-only")?.textContent ?? button.textContent;
      return `${name}, ${holes.length ? "cut" : "whole"} and ${window.faintest === 1 ? "in sight" : "faint"}`;
    },
  });
}

const askForUpdate = (page) => page.evaluate(() => window.askForUpdate());
await check("no update found, and closed", "scene=4", "Gmail", async ({ page, button, press }) => {
  await button("Gmail").focus();
  await askForUpdate(page);
  await button("Close").waitFor();
  await page.waitForTimeout(settle);
  await press("Escape");
});
await check("update downloaded with Return", "scene=4&update=many", "Install and relaunch", async ({ page, button, press }) => {
  await askForUpdate(page);
  await button("Install update").waitFor();
  await page.waitForTimeout(settle);
  await press("Enter");
  await button("Install and relaunch").waitFor();
});
await check("update download stopped with Escape", "scene=4&update=many&stay", "Install update", async ({ page, button, press }) => {
  await askForUpdate(page);
  await button("Install update").waitFor();
  await page.waitForTimeout(settle);
  await press("Enter");
  await button("Cancel").waitFor();
  await press("Escape");
});
await check("update left for later on a sheet", "scene=4&update=many", "Name", async ({ page, button, settings }) => {
  await settings("Gmail");
  await page.getByLabel("Name").focus();
  await askForUpdate(page);
  await button("Later").click();
});
await check("update found by itself, and left for later", "scene=4&update=many&found", "Docs", async ({ button }) => {
  await button("Docs").focus();
  await button("Later").click();
});

await browser.close();
await server.close();
process.exit(failed ? 1 : 0);
