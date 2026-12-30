import { expect, test } from "vitest";
import { choose, STOP } from "./choose.mjs";

const rule = (optOut, more) => ({
  name: "one",
  detectCmp: [{ exists: "#banner" }],
  detectPopup: [{ visible: "#banner" }],
  optOut,
  optIn: [{ click: "#banner .accept" }],
  ...more,
});
const reject = { click: "#banner .reject" };
const untick = { click: "#banner input:checked", all: true, optional: true };
const left = (optOut, more) => {
  const { reason, rule: chosen } = choose(rule(optOut, more));
  return reason ?? chosen.optOut;
};

test("a rule that rejects is taken as it is", () => {
  expect(left([{ wait: 500 }, reject])).toEqual([{ wait: 500 }, reject]);
  const open = { click: "#banner .settings" };
  const save = { click: "#banner .save" };
  expect(left([open, untick, save])).toEqual([open, untick, save]);
});

test("generated rules, rules that hide and rules that need the page's own code are left out", () => {
  expect(left([reject], { name: "auto_x" })).toBe("generated");
  expect(left([reject], { cosmetic: true })).toBe("hides");
  expect(left([reject], { detectPopup: [{ eval: "EVAL_X" }] })).toBe("code");
  expect(left([{ eval: "EVAL_X" }])).toBe("code");
  expect(left([{ hide: "#banner" }])).toBe("accepts");
});

test("so is what accepts, only closes, or saves what may be ticked", () => {
  for (const selector of ["#banner .accept", "#banner .close", "#banner .ok", "#banner .save"]) {
    expect(left([{ click: selector }])).toBe("accepts");
  }
  const shared = { optIn: [{ click: "#banner button" }] };
  expect(left([{ click: "#banner button" }], shared)).toBe("accepts");
});

test("a way that doesn't reject stops, and the others stay", () => {
  const either = (otherwise) => [{ if: { exists: ".reject" }, then: [reject], else: otherwise }];
  for (const otherwise of [[{ hide: "#banner" }], [{ click: ".close" }], [{ eval: "EVAL_X" }], [{ click: ".settings" }, { click: ".save" }]]) {
    expect(left(either(otherwise))).toEqual(either([STOP]));
  }
});

test("hiding is left out where the rule goes on without it", () => {
  expect(left([{ hide: "#banner" }, reject])).toEqual([reject]);
  expect(left([reject, { eval: "EVAL_X" }])).toEqual([reject]);
});

test("of several buttons only those that reject are kept", () => {
  expect(left([{ click: "#banner .close, #banner .reject" }])).toEqual([reject]);
  expect(left([{ click: ["#host", ".close, .reject"] }])).toEqual([{ click: ["#host", ".reject"] }]);
});

test("where names give no hint, the button has to say it", () => {
  expect(choose(rule([{ click: "#banner button:last-child" }]))).toMatchObject({ needsLabel: true });
  expect(choose(rule([reject]))).toMatchObject({ needsLabel: false });
});
