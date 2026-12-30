import { expect, test } from "vitest";
import { toLines } from "./build.mjs";
import { alternatives, pick } from "./pick.mjs";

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
  expect(line).toEqual([["#host", ".no", "#banner,.bar,#host", ""]]);
  expect(buttons([{ click: ["iframe", ".no"] }])).toBeNull();
});
