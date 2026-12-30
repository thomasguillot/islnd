import { tileColors } from "@islnd/ui/palette";
import { describe, expect, it } from "vitest";
import { appLetter, demo, moveTo, readHost, suggestColor, suggestName, type App } from "./app";

describe("readHost", () => {
  it.each([
    ["example.com", "example.com"],
    ["  HTTPS://Mail.Example.com/inbox?a=1#b ", "mail.example.com"],
    ["www.example.com", "example.com"],
    ["my-site.co.uk", "my-site.co.uk"],
    ["example.com:8443", "example.com"],
    ["localhost:3000", "localhost"],
    ["192.168.1.10", "192.168.1.10"],
    ["münchen.de", "münchen.de"],
    ["пример.рф", "пример.рф"],
    ["例え.jp", "xn--r8jz45g.jp"],
    ["xn--mnchen-3ya.de", "münchen.de"],
  ])("reads %j", (text, host) => expect(readHost(text)).toBe(host));

  it.each(["", " ", "gmail", "two words", "a b.com", "https://", "example.com and more", "mail.", "a..com", "http://example.com"])("refuses %j", (text) =>
    expect(readHost(text)).toBe(""),
  );
});

describe("suggestName", () => {
  it.each([
    [demo.host, "Postcard"],
    ["example.com", "Example"],
    ["mail.example.com", "Example"],
    ["example.com.", "Example"],
    ["münchen.de", "München"],
    ["localhost", "Localhost"],
    ["192.168.1.10", "192.168.1.10"],
    ["xn--pple-43d.com", "xn--pple-43d.com"],
  ])("names %s", (host, name) => expect(suggestName(host)).toBe(name));

  it("keeps to the 24 characters a name may have", () => {
    expect(suggestName(`${"a".repeat(300)}.com`)).toBe(`A${"a".repeat(23)}`);
  });
});

describe("suggestColor", () => {
  it("gives the same color for the same address, never white", () => {
    for (const host of ["a.com", "example.com", "mail.example.org", "zz.io"]) {
      expect(suggestColor(host)).toBe(suggestColor(host));
      expect(tileColors.filter((color) => color !== "white")).toContain(suggestColor(host));
    }
  });
});

describe("the letter, as the app picks it", () => {
  it.each([
    ["Éclair", "É"],
    ["øl", "Ø"],
    ["Łódź", "Ł"],
    ["ßa", "S"],
    ["42 things", "4"],
    ["🌴 Palm", "P"],
    ["  …quiet", "Q"],
  ])("of %j is %j", (name, letter) => expect(appLetter(name, "example.com")).toBe(letter));

  it.each(["", "🌴", "日本"])("comes from the address for %j", (name) => {
    expect(appLetter(name, "example.com")).toBe("E");
  });

  it("is A when neither has one", () => expect(appLetter("", "例え.例え")).toBe("A"));
});

describe("moving to another address", () => {
  const start: App = { host: demo.host, symbol: demo.symbol, color: demo.color };
  const untouched = { name: false, symbol: false, color: false };

  it("uses the letter and a color of the address", () => {
    expect(moveTo(start, untouched, "example.com")).toEqual({
      host: "example.com",
      symbol: "letter",
      color: suggestColor("example.com"),
    });
  });

  it("keeps a picked symbol and color", () => {
    const picked: App = { ...start, symbol: "camera", color: "purple" };
    expect(moveTo(picked, { name: false, symbol: true, color: true }, "example.com")).toEqual({
      ...picked,
      host: "example.com",
    });
  });

  it("keeps only what was picked", () => {
    const picked: App = { ...start, color: "teal" };
    expect(moveTo(picked, { ...untouched, color: true }, "example.com")).toMatchObject({ symbol: "letter", color: "teal" });
  });

  it("returns to the envelope for the demo address", () => {
    const moved = moveTo(start, untouched, "example.com");
    expect(moveTo(moved, untouched, demo.host)).toEqual(start);
  });
});
