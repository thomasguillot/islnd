import { createInstance } from "i18next";
import { initReactI18next } from "react-i18next";
import en from "./locales/en/common.json";
import enGB from "./locales/en-GB/common.json";

export const translations = { en: { common: en }, "en-GB": { common: enGB } };

export function languageFor(locale: string): keyof typeof translations {
  return locale === "en-GB" ? "en-GB" : "en";
}

export function setUpI18n(locale: string) {
  const i18n = createInstance();
  void i18n.use(initReactI18next).init({
    resources: translations,
    lng: languageFor(locale),
    fallbackLng: "en",
    defaultNS: "common",
    initAsync: false,
    interpolation: { escapeValue: false },
  });
  return i18n;
}
