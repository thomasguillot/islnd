import { expect, test } from "vitest";
import { alternatives, meaning, target } from "./words.mjs";

test("a selector is split at its own commas only", () => {
  expect(alternatives(`a[title="x, y"], :is(.b, .c) d,e\\,f`)).toEqual([`a[title="x, y"]`, ":is(.b, .c) d", "e\\,f"]);
});

test("what counts is where a selector ends, without what it leaves out", () => {
  expect(target(".accept-banner > .buttons .no")).toEqual([".no"]);
  expect(target(".deny span")).toEqual([".deny span"]);
  expect(target("button.x:not(.accept):has(.reject)")).toEqual(["button.x"]);
  expect(target("#a :is(.deny, .none)")).toEqual(["#a .deny", "#a .none"]);
});

test.each([
  ["#onetrust-reject-all-handler", "reject"],
  [".btn-accept-necessary", "reject"],
  ["#continue-without-accepting", "reject"],
  [".cookie-only", "reject"],
  [".settings-link", "open"],
  ["input[type=checkbox]:checked", "untick"],
  ["button[role=switch][aria-checked=true]", "untick"],
  [".save-preferences", "save"],
  ["#accept-selected", "save"],
  [".accept", "bad"],
  [".cookieModalComponent-accept", "bad"],
  ["#consent-accept-all", "bad"],
  [".btn-ok", "bad"],
  [".got-it", "bad"],
  [".close", "bad"],
  ["input[type=checkbox]", "bad"],
  ["#x button:only-child", "unknown"],
  ["div:last-child", "unknown"],
])("%s is taken as %s", (selector, kind) => {
  expect(meaning(selector, false)).toBe(kind);
});

test("what accepting presses too says nothing about rejecting", () => {
  expect(meaning("div:last-child", true)).toBe("bad");
  expect(meaning("#accept-selected", true)).toBe("bad");
  expect(meaning(".settings-link", true)).toBe("open");
});
