import { expect, test } from "vitest";
import { hints, marks } from "./hint.mjs";

test.each([
  ["^https?://(www\\.)?example\\.com/", ["example.com/"]],
  ["^https://(\\w+\\.)?(one|two)\\.org/a", [".org/a"]],
  ["^https?://shops?\\.example\\.[a-z.]+/", [".example."]],
  ["^https?://a\\d{1,3}bc\\.net/|^https?://www\\.other\\.net/", ["bc.net/", "://www.other.net/"]],
])("%s asks for %s", (pattern, parts) => {
  expect(hints(pattern)).toEqual(parts);
});

test("a rule asks for an ID or a class that its banner can't be without", () => {
  expect(marks([{ exists: "#banner .button" }])).toEqual(["#banner"]);
  expect(marks([{ exists: "div.banner > .button:not(.x)" }])).toEqual([".button"]);
  expect(marks([{ exists: ".a, #b" }])).toEqual([".a", "#b"]);
  expect(marks([{ exists: ["#host", ".inside"] }])).toEqual(["#host"]);
  expect(marks([{ exists: "dialog" }, { any: [{ exists: "#a" }, { visible: ".b" }] }])).toEqual(["#a", ".b"]);
});

test("or for nothing, when it could be there without one", () => {
  for (const step of [
    { exists: "[data-banner]" },
    { exists: "[id='#a']" },
    { exists: "#a, [data-b]" },
    { exists: ":is(#a, #b)" },
    { exists: "#a", negated: true },
    { exists: "#a", optional: true },
    { visible: "#a", check: "none" },
    { exists: "xpath///*[@id='a']" },
    { exists: ".z-\\[70\\]" },
  ]) {
    expect(marks([step])).toBeNull();
  }
});
