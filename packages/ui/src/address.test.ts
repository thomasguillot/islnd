import { describe, expect, test } from "vitest";
import { hostOf, readAddress } from "./address";

// The cases of parse_address in crates/islnd-core, which has the last word on an address.
describe("as the core reads it", () => {
  test.each([
    ["mail.google.com", "https://mail.google.com/"],
    ["  docs.google.com/a?b=1 ", "https://docs.google.com/a?b=1"],
    ["HTTPS://Example.com", "https://example.com/"],
    ["localhost:3000", "https://localhost:3000/"],
    ["127.0.0.1:3000", "https://127.0.0.1:3000/"],
    ["//example.com", "https://example.com/"],
    ["example.com/?next=http://other.com", "https://example.com/?next=http://other.com"],
    ["http://localhost:3000", "http://localhost:3000/"],
    ["http://127.0.0.1:8080", "http://127.0.0.1:8080/"],
    ["http://news.test/a", "http://news.test/a"],
    ["-.com", "https://-.com/"],
    ["example.com.", "https://example.com./"],
    ["example.com:8443", "https://example.com:8443/"],
    ["192.168.1.10", "https://192.168.1.10/"],
    ["münchen.de", "https://xn--mnchen-3ya.de/"],
  ])("accepts %j", (text, address) => expect(readAddress(text)?.href).toBe(address));

  test.each([
    "",
    "   ",
    "http://example.com",
    "http://test",
    "http://.test",
    "https://localhost./",
    "http://news.test.example.com",
    "http://localhost.example.com",
    "file:///etc/passwd",
    "ftp://example.com",
    "javascript:alert(1)",
    "data:text/html,hi",
    "mailto:someone@example.com",
    "https://user:pw@example.com",
    "https://user@example.com",
    "user:pw@example.com",
    "gmail",
    "gmail.",
    "github.",
    ".",
    "a..com",
    "https://",
    "my site.com",
    "1234",
    "1234.",
    "1234/a.b",
    "http://1234",
    "0x7f000001",
    "1.1",
    "127.1",
    "0x7f.1",
    "0x7f.0.0.1",
    "0177.0.0.1",
    "https://1234/",
  ])("refuses %j", (text) => expect(readAddress(text)).toBeNull());
});

test("gives the host without www in readable letters, or what was typed as long as it has none", () => {
  expect(hostOf("www.example.com/mail")).toBe("example.com");
  expect(hostOf("HTTPS://Example.com:8443/")).toBe("example.com");
  expect(hostOf("www.münchen.de")).toBe("münchen.de");
  expect(hostOf("xn--e1afmkfd.xn--p1ai")).toBe("пример.рф");
  expect(hostOf("exa")).toBe("exa");
});
