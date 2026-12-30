import { expect, test } from "vitest";
import { canBeHex, readHex, toHex, toHsv } from "./hsv";

test("a color survives the way to hue, saturation and brightness and back", () => {
  for (let red = 0; red < 256; red += 15) {
    for (let green = 0; green < 256; green += 15) {
      for (let blue = 0; blue < 256; blue += 15) {
        const hex = `#${[red, green, blue].map((value) => value.toString(16).padStart(2, "0")).join("")}`;
        expect(toHex(toHsv(hex))).toBe(hex);
      }
    }
  }
});

test("a gray keeps the hue it is given", () => {
  expect(toHsv("#808080", 200).hue).toBeCloseTo(200);
});

test("typed text is read strictly", () => {
  expect(readHex(" #AbCdEf ")).toBe("#abcdef");
  expect(readHex("abcdef")).toBe("#abcdef");
  expect(readHex("#abc")).toBeNull();
  expect(readHex("#abc", true)).toBe("#aabbcc");
  for (const wrong of ["", "#", "##123456", "#1234567", "12 34 56", "#ggg"]) expect(readHex(wrong, true)).toBeNull();
  expect(["", "#1", "12345"].every(canBeHex)).toBe(true);
  expect(["#g", "1234567", "rgb(1)"].some(canBeHex)).toBe(false);
});
