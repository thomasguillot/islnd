import { readFileSync } from "node:fs";
import { expect, test } from "vitest";
import { chooseAll, make } from "./build.mjs";
import { uses } from "./choose.mjs";

const { files, counts } = await make();
const { rules } = chooseAll();

test("what the apps get is what this builds", () => {
  for (const [name, text] of Object.entries(files)) {
    const built = readFileSync(new URL(`../../../runtime/cookies/${name}`, import.meta.url), "utf8");
    expect(built === text, `run "pnpm --dir packages/cookies build" for ${name}`).toBe(true);
  }
});

test("no rule hides, changes the look of a page or needs its code", () => {
  const names = ["eval", "hide", "stylesheet", "setStyle", "addStyle", "removeClass"];
  for (const { name, detectCmp, detectPopup, optOut, optIn } of rules) {
    for (const steps of [detectCmp, detectPopup, optOut]) expect(uses(steps, names), name).toBe(false);
    expect(optIn, name).toEqual([]);
  }
});

test("the script holds no code for the page, no guessing and no way to talk to the app", () => {
  for (const [name, text] of Object.entries(files)) {
    expect(text, name).not.toMatch(/\beval\(|new Function|postMessage|messageHandlers|XMLHttpRequest|fetch\(|importScripts/);
    expect(text, name).not.toMatch(/setUserDisagreeToAll|Didomi\.|window\.Cookiebot/);
    expect(text, name).not.toMatch(/[^\x00-\x7f]/);
  }
});

test("the numbers in the README are right", () => {
  const readme = readFileSync(new URL("../README.md", import.meta.url), "utf8");
  for (const count of Object.values(counts)) expect(readme).toMatch(new RegExp(`\\b${count.toLocaleString("en-US")}\\b`));
});
