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
