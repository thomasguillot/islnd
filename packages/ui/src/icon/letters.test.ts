import { expect, test } from "vitest";
import { letterOf } from "./letters";

test.each([
  ["Éclair", "example.com", "É"],
  ["", "example.com", "E"],
  ["日本", "example.com", "E"],
  ["пример.рф", "пример.рф", "A"],
  ["", "", "A"],
])("the letter of %j at %j is %s", (name, host, letter) => expect(letterOf(name, host)).toBe(letter));
