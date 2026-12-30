import { expect, test } from "vitest";
import { toLines } from "./build.mjs";
import { alternatives, pick, surroundings, telling } from "./pick.mjs";

const rule = (optOut, more) => ({
  name: "one",
  detectCmp: [{ exists: "#banner" }],
  detectPopup: [{ visible: "#banner, .bar" }],
  optOut,
  optIn: [{ click: "#banner .yes" }],
  ...more,
});
const buttons = (optOut, more) => pick(rule(optOut, more))?.buttons ?? null;

test("a selector is split at its own commas only", () => {
  expect(alternatives(`a[title="x, y"], :is(.b, .c) d,e\\,f`)).toEqual([`a[title="x, y"]`, ":is(.b, .c) d", "e\\,f"]);
});

test("a rule gives its first press and its banner", () => {
  expect(pick(rule([{ wait: 500 }, { click: "#banner .no" }, { click: "#more .no" }]))).toMatchObject({
    buttons: [["#banner .no"]],
    banners: [["#banner"], [".bar"]],
    url: "",
    main: true,
    frame: false,
  });
});

test("on each of its ways, but not what comes after one was opened", () => {
  const either = { if: { exists: ".no" }, then: [{ click: ".no" }], else: [{ click: ".settings" }, { click: ".save" }] };
  expect(buttons([either, { click: ".later" }])).toEqual([[".no"]]);
  expect(buttons([{ click: ".first", optional: true }, { click: ".second" }])).toEqual([[".first"], [".second"]]);
});

test("nothing is taken from rules that hide, were generated or only accept, save or tick", () => {
  expect(buttons([{ click: ".no" }], { cosmetic: true })).toBeNull();
  expect(buttons([{ click: ".no" }], { name: "auto_x" })).toBeNull();
  for (const selector of ["#banner .yes", ".save", ".settings", "label.no", "input:checked", "input[type=checkbox]", "xpath///button"]) {
    expect(buttons([{ click: selector }]), selector).toBeNull();
  }
  expect(buttons([{ hide: "#banner" }])).toBeNull();
  expect(buttons([{ eval: "EVAL_X" }])).toBeNull();
});

test("a shadow root is kept apart, and frames in the page are left alone", () => {
  const line = toLines(pick(rule([{ click: ["#host", ".no"] }])));
  expect(line).toEqual([["#host", ".no", "#host", "", 0, 0]]);
  expect(buttons([{ click: ["iframe", ".no"] }])).toBeNull();
});

test.each([
  ["#onetrust-banner-sdk", 2],
  [".cookie-bar .close", 2],
  ["[data-consent] button", 2],
  [".osano-cm-window", 1],
  ["div[class*=Card__]", 0],
  [".no", 0],
  ["#root > div.fixed", 0],
  ["#modal .btn", 0],
  ["#rejectAllButton", 0],
  ["#cb-RejectAll", 0],
  ["#continueWithoutAccepting", 0],
  ["#deny_full_submit_1", 0],
  ["div:has(a[href*=cookie])", 0],
])("%s is worth %i as the name of a banner", (selector, worth) => {
  expect(telling(selector)).toBe(worth);
});

test("a button's selector says what is around it", () => {
  expect(surroundings("#banner > .buttons .no")).toBe("#banner > .buttons");
  expect(surroundings("#banner button[title='a > b']")).toBe("#banner");
  expect(surroundings("#banner .yes + .no")).toBe("#banner");
  expect(surroundings(".no")).toBe("");
});

test("a rule for any address needs a banner that only a banner would be", () => {
  const card = { detectCmp: [{ exists: ".Card" }], detectPopup: [{ visible: ".Card" }] };
  expect(toLines(pick(rule([{ click: ".Card .no" }], card)))[0][1]).toBe("");
  const site = { ...card, runContext: { urlPattern: "^https://example\\.com/" } };
  expect(toLines(pick(rule([{ click: ".Card .no" }], site)))).toEqual([["", ".Card .no", ".Card", "^https://example\\.com/", 0, 1]]);
  const drupal = { ...card, detectCmp: [{ exists: "#drupalorg-crosssite-gdpr" }] };
  expect(toLines(pick(rule([{ click: ".no" }], drupal)))).toEqual([["", ".no", "#drupalorg-crosssite-gdpr", "", 0, 0]]);
});
