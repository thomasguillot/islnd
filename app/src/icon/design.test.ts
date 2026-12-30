import { expect, test } from "vitest";
import { readDesign } from "./design";

test("reads back the ten colors and well formed custom ones, and nothing else", () => {
  const read = (color: unknown) => readDesign({ kind: "letter", letter: "A", color, picked: true }, "A");
  expect(read("red")).toMatchObject({ color: "red" });
  expect(read("#1a2b3c")).toMatchObject({ color: "#1a2b3c" });
  for (const wrong of ["#1A2B3C", "#abc", '#123456"/>', "url(#tile)", 7, undefined]) expect(read(wrong)).toBeNull();
});
