import { expect, test } from "vitest";
import { hostOf, isSameAddress, presetAt, readAddress, shorten, suggest } from "./address";

test("reads what can be an address", () => {
  for (const text of ["example.com", " example.com ", "https://a.example.com/b?c", "localhost:3000", "http://127.0.0.1:80"]) {
    expect(readAddress(text), text).not.toBeNull();
  }
  for (const text of ["", " ", "gmail", "two words", "a b.com", "https://"]) expect(readAddress(text), text).toBeNull();
});

test("shows an address without what goes without saying", () => {
  expect(shorten("https://example.com/")).toBe("example.com");
  expect(shorten("https://example.com/mail/")).toBe("example.com/mail/");
  expect(shorten("http://127.0.0.1:80/")).toBe("http://127.0.0.1:80");
  expect(hostOf("www.example.com/mail")).toBe("example.com");
  expect(hostOf("exa")).toBe("exa");
});

test("knows the same address however it is written", () => {
  expect(isSameAddress("example.com", "https://Example.com/")).toBe(true);
  expect(isSameAddress("example.com", "example.com/mail")).toBe(false);
  expect(isSameAddress("not one", "nor this")).toBe(false);
  expect(presetAt("mail.google.com")?.name).toBe("Gmail");
  expect(presetAt("mail.google.com/mail/u/1")).toBeNull();
});

test("suggests by name first, then by address", () => {
  const names = (text: string) => suggest(text).map(({ name }) => name);
  expect(names("d")[0]).toBe("Docs");
  expect(names("https://www.fig")).toEqual(["Figma"]);
  expect(names("google")).toHaveLength(5);
  expect(names("")).toEqual([]);
});

test("shows an international address in its own letters", () => {
  expect(hostOf("xn--mnchen-3ya.de")).toBe("münchen.de");
});
