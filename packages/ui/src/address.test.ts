import { expect, test } from "vitest";
import { hostOf, readAddress } from "./address";

test("reads what can be an address", () => {
  for (const text of ["example.com", " example.com ", "https://a.example.com/b?c", "localhost:3000", "http://127.0.0.1:80", "example.com:8443", "http://192.168.1.10", "münchen.de"]) {
    expect(readAddress(text), text).not.toBeNull();
  }
  for (const text of ["", " ", "gmail", "two words", "a b.com", "https://"]) expect(readAddress(text), text).toBeNull();
});

test("gives the host without www, or what was typed as long as it has none", () => {
  expect(hostOf("www.example.com/mail")).toBe("example.com");
  expect(hostOf("HTTPS://Example.com:8443/")).toBe("example.com");
  expect(hostOf("exa")).toBe("exa");
});
