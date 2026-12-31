import { readFileSync } from "node:fs";
import { expect, test } from "vitest";
import { make } from "./build.mjs";

const { files, counts } = await make();
const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");

test("what the apps get is what this builds", () => {
  for (const [name, text] of Object.entries(files)) {
    expect(read(`../../../runtime/cookies/${name}`) === text, `run "pnpm --dir packages/cookies build" for ${name}`).toBe(true);
  }
});

test("the files with the library's selectors say so", () => {
  for (const text of [files["page-rules.js"], files["frame-rules.js"], read("./more-rules.mjs")]) {
    expect(text.slice(0, 500)).toMatch(/Autoconsent 19\.6\.0[^]*Mozilla Public License 2\.0/);
    expect(text.slice(0, 500)).toContain("https://www.npmjs.com/package/@duckduckgo/autoconsent/v/19.6.0");
  }
});

test("the script has no code of the library, runs no other and talks to nobody", () => {
  const script = files["reject.js"];
  expect(script).not.toMatch(/\beval\(|new Function|postMessage|messageHandlers|XMLHttpRequest|fetch\(|autoconsent|detectCmp/i);
  for (const text of Object.values(files)) expect(text).not.toMatch(/[^\x00-\x7f]/);
});

test("the numbers in the README are right", () => {
  for (const count of Object.values(counts)) expect(read("../README.md")).toMatch(new RegExp(`\\b${count.toLocaleString("en-US")}\\b`));
});
