import { expect, test } from "vitest";
import { isSignIn } from "./places";

const places = ["accounts.google.com", "okta.com", "github.com/login"];

test.each([
  ["https://accounts.google.com/signin", true],
  ["https://work.okta.com/", true],
  ["https://github.com/login?x", true],
  ["https://github.com/thomasguillot", false],
  ["https://gist.github.com/login", false],
  ["https://notokta.com/", false],
  ["https://okta.com.example.com/", false],
  ["https://mail.google.com/", false],
])("%s: %s", (address, is) => {
  expect(isSignIn(address, [], places)).toBe(is);
});

test("a frame inside such a page counts, whatever is around it", () => {
  expect(isSignIn("https://cdn.example.com/", ["https://work.okta.com"], places)).toBe(true);
  expect(isSignIn("https://cdn.example.com/", ["null", "https://example.com"], places)).toBe(false);
});
