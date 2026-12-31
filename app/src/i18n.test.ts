import { expect, test } from "vitest";
import { errorCodes } from "./bindings";
import { languageFor, translations } from "./i18n";

test("British English is used on a British Mac and US English anywhere else", () => {
  expect(languageFor("en-GB")).toBe("en-GB");
  for (const locale of ["en-US", "en", "fr-FR", ""]) expect(languageFor(locale)).toBe("en");
});

test("every error code has a message in both languages", () => {
  for (const { common } of Object.values(translations)) {
    expect(Object.keys(common.errors).sort()).toEqual([...errorCodes].sort());
  }
});

test("both languages have the same words, except for spelling", () => {
  const paths = (value: object, at = ""): string[] =>
    Object.entries(value).flatMap(([key, inner]) =>
      typeof inner === "string" ? [`${at}${key}`] : paths(inner as object, `${at}${key}.`),
    );
  expect(paths(translations["en-GB"].common)).toEqual(paths(translations.en.common));
});

test("the size message gives the limit of every kind of picture", () => {
  for (const { common } of Object.values(translations)) {
    expect(common.errors.picture_too_large).toContain("3 MB, 1 MB for SVG and ICO, or 10 MB for ICNS");
  }
});
