import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, test } from "vitest";
import { partsOf, topics } from "./index";

const read = (path: string) => readFileSync(join(import.meta.dirname, "../../..", path), "utf8");

const questions = topics.flatMap((topic) => topic.questions);
const everything = [...topics.map(({ title }) => title), ...questions.flatMap(({ question, answer }) => [question, answer])];

const texts = (value: unknown): string[] =>
  typeof value === "string" ? [value] : Object.values(value as object).flatMap(texts);

/** What the menus of islnd, and the menus, questions and top row of a made app say. */
function outsideThePage() {
  const files = ["app/src-tauri/src/menu.rs", "runtime/src/menu.rs", "runtime/src/blocking.rs"];
  const rust = files.map(read).join().replaceAll("\\u{2026}", "…");
  const page = read("runtime/ui/index.html");
  return [...rust.matchAll(/"([^"\n]+)"/g), ...page.matchAll(/>([^<>\n]+)<\/button>/g)].map(([, text]) => text!);
}

describe("the names of controls", () => {
  const named = questions.flatMap(({ id, answer }) =>
    partsOf(answer).filter(({ isName }) => isName).map(({ text }) => [text, id] as const),
  );

  test("are found in the answers", () => expect(named.length).toBeGreaterThan(15));

  test.each(["en", "en-GB"])("are on a control that is there, in %s", (locale) => {
    const known = new Set([...texts(JSON.parse(read(`app/src/locales/${locale}/common.json`))), ...outsideThePage()]);
    expect(named.filter(([name]) => !known.has(name))).toEqual([]);
  });

  test("have an asterisk on both sides", () => {
    for (const { id, answer } of questions) expect(answer.split("*").length % 2, id).toBe(1);
  });
});

test("the limits for images are those that islnd keeps to", () => {
  const limits = read("app/src-tauri/src/drawing.rs") + read("app/src-tauri/src/drawing/source.rs");
  const number = (name: string) => Number(new RegExp(`const ${name}: \\w+ = (\\d+)(?: << 20)?;`).exec(limits)?.[1]);
  const answer = questions.find(({ id }) => id === "icon-files")!.answer.replaceAll("\u00a0", " ");
  expect(answer).toContain(`up to ${number("PICTURE_LIMIT")} MB and ${number("PIXEL_LIMIT").toLocaleString("en-US")} pixels`);
  expect(answer).toContain(`SVG or ICO can be up to ${number("DRAWING_LIMIT")} MB, and an ICNS up to ${number("ICNS_LIMIT")} MB`);
});

test("every question has an address of its own", () => {
  const ids = questions.map(({ id }) => id);
  expect(new Set(ids).size).toBe(ids.length);
  for (const id of ids) expect(id).toMatch(/^[a-z]+(-[a-z]+)*$/);
});

test("an answer has three sentences at most", () => {
  for (const { id, answer } of questions) expect(answer.split(/[.?!](?:\s|$)/).filter(Boolean).length, id).toBeLessThanOrEqual(3);
});

test("the words suit both US and British English", () => {
  const differs = /colou?r|favou?r|behaviou?r|cent(?:er|re)|gr[ae]y|catalog|dialog|licen[cs]e|cancell?ed|\w{3,}(?:iz|is)(?:e|ed|es|ing|ation)\b/i;
  const same = /\b(?:otherwise|promise|exercise|raise|advertis\w+)\b/gi;
  for (const text of everything) expect(text.replace(same, "")).not.toMatch(differs);
});

test("the words are plain, with islnd in lower case", () => {
  for (const text of everything) expect(text).not.toMatch(/Islnd|ISLND|—|\b(?:simply|just|easily)\b/);
});

test("an answer is split at the names in it", () => {
  expect(partsOf("Click *Save* or *Cancel*.")).toEqual([
    { text: "Click ", isName: false },
    { text: "Save", isName: true },
    { text: " or ", isName: false },
    { text: "Cancel", isName: true },
    { text: ".", isName: false },
  ]);
});
