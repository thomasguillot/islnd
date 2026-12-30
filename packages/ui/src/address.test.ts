import { describe, expect, test } from "vitest";
import cases from "../../../crates/islnd-core/tests/addresses.json";
import { hostOf, readAddress } from "./address";

// The core reads the same cases, and it has the last word on an address.
describe("as the core reads it", () => {
  test.each(cases.accepted)("accepts %j", (text, address) => expect(readAddress(text!)?.href).toBe(address));

  test.each(cases.refused)("refuses %j", (text) => expect(readAddress(text)).toBeNull());
});

test("gives the host without www in readable letters, or what was typed as long as it has none", () => {
  expect(hostOf("www.example.com/mail")).toBe("example.com");
  expect(hostOf("HTTPS://Example.com:8443/")).toBe("example.com");
  expect(hostOf("www.münchen.de")).toBe("münchen.de");
  expect(hostOf("xn--e1afmkfd.xn--p1ai")).toBe("пример.рф");
  expect(hostOf("exa")).toBe("exa");
});
