import { expect, test } from "vitest";
import { letterOf } from "./letters";

test.each([
  ["Éclair", "example.com", "É"],
  ["", "example.com", "E"],
  ["日本", "example.com", "E"],
  ["пример.рф", "пример.рф", "A"],
  ["", "", "A"],
  ["Пример", "пример.com", "A"],
  ["例え", "例え.jp", "A"],
  ["例え", "xn--r8jz45g.jp", "A"],
  ["", "xn--pple-43d.com", "A"],
  ["", "xn--pple-43d.example.com", "E"],
  ["", "mail.example.com.", "M"],
  ["", "münchen.de", "M"],
  ["", "localhost", "L"],
])("the letter of %j at %j is %s", (name, host, letter) => expect(letterOf(name, host)).toBe(letter));
