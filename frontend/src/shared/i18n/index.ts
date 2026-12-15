import i18n from "i18next";
import ICU from "i18next-icu";
import { initReactI18next } from "react-i18next";

import enCommon from "@/locales/en/common.json";
import frCommon from "@/locales/fr/common.json";

/** English is the source language; every other language is a translation. */
export const SOURCE_LANGUAGE = "en";

export const resources = {
  en: { common: enCommon },
  fr: { common: frCommon },
} as const;

export type SupportedLanguage = keyof typeof resources;

export const SUPPORTED_LANGUAGES = Object.keys(resources) as SupportedLanguage[];

/** Picks the first supported language from the user's preferences, or English. */
export function detectLanguage(preferred: readonly string[]): SupportedLanguage {
  for (const tag of preferred) {
    const base = tag.toLowerCase().split("-")[0];
    const match = SUPPORTED_LANGUAGES.find((language) => language === base);
    if (match) {
      return match;
    }
  }
  return SOURCE_LANGUAGE;
}

export async function initI18n(language: SupportedLanguage = detectLanguage(navigator.languages)) {
  await i18n
    .use(ICU)
    .use(initReactI18next)
    .init({
      resources,
      lng: language,
      fallbackLng: SOURCE_LANGUAGE,
      supportedLngs: SUPPORTED_LANGUAGES,
      defaultNS: "common",
      ns: ["common"],
      interpolation: { escapeValue: false },
      returnNull: false,
    });
  document.documentElement.lang = i18n.language;
  return i18n;
}

export default i18n;
