import { tileColors } from "@islnd/ui/palette";
import { describe, expect, it } from "vitest";
import { appLetter, demo, firstLetter, moveTo, readHost, suggestColor, suggestName, type App } from "./app";

describe("readHost", () => {
  it.each([
    ["example.com", "example.com"],
    ["  HTTPS://Mail.Example.com/inbox?a=1#b ", "mail.example.com"],
    ["example.com and more", "example.com"],
    ["my-site.co.uk", "my-site.co.uk"],
  ])("reads %j", (text, host) => expect(readHost(text)).toBe(host));

  it.each(["", "example", "localhost", "example.c", "exa_mple.com", "example.com:8080", "https://"])(
    "refuses %j",
    (text) => expect(readHost(text)).toBe(""),
  );
});

describe("suggestName", () => {
  it.each([
    [demo.host, "Postcard"],
    ["example.com", "Example"],
    ["www.example.com", "Example"],
    ["mail.example.com", "Example"],
  ])("names %s", (host, name) => expect(suggestName(host)).toBe(name));
});

describe("suggestColor", () => {
  it("gives the same color for the same address, never white", () => {
    for (const host of ["a.com", "example.com", "mail.example.org", "zz.io"]) {
      expect(suggestColor(host)).toBe(suggestColor(host));
      expect(tileColors.filter((color) => color !== "white")).toContain(suggestColor(host));
    }
  });
});

describe("the letter", () => {
  it.each([
    ["Éclair", "E"],
    ["øl", "O"],
    ["Łódź", "L"],
    ["ßa", "S"],
    ["42 things", "4"],
    ["🌴 Palm", "P"],
    ["  …quiet", "Q"],
    ["🌴", ""],
    ["", ""],
    ["日本", ""],
  ])("of %j is %j", (name, letter) => expect(firstLetter(name)).toBe(letter));

  it("falls back to the address, then to A", () => {
    expect(appLetter("🌴", "example.com")).toBe("E");
    expect(appLetter("", "")).toBe("A");
  });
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
