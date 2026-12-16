import i18n, { type BackendModule, type PostProcessorModule } from "i18next";
import ICU from "i18next-icu";
import { initReactI18next } from "react-i18next";
import { create } from "zustand";
import { persist } from "zustand/middleware";

import { PSEUDO_LANGUAGE, pseudoLocalize } from "@/shared/i18n/pseudo";

/** English is the source language; every other language is a translation. */
export const SOURCE_LANGUAGE = "en";
export const SUPPORTED_LANGUAGES = ["en", "fr"] as const;
export type SupportedLanguage = (typeof SUPPORTED_LANGUAGES)[number];

/**
 * One JSON file per namespace and language:
 * src/locales/<language>/<namespace>.json. Keys are written in full in the
 * code ("shell:sidebar.customize") so that `task i18n:check` can find them.
 */
const BASE_NAMESPACES = [
  "common",
  "shell",
  "ui",
  "settings",
  "commands",
  "views",
  "projects",
  "terminal",
  "discovery",
  "git",
  "github",
];
/** "dev" holds the texts of the development tools (component gallery). */
export const NAMESPACES: readonly string[] = import.meta.env.DEV
  ? [...BASE_NAMESPACES, "dev"]
  : BASE_NAMESPACES;

type Messages = Record<string, unknown>;
const loaders = import.meta.glob<{ default: Messages }>("../../locales/*/*.json");

/** Loads the files of the active language only, on demand. */
const lazyBackend: BackendModule = {
  type: "backend",
  init: () => undefined,
  read(language, namespace, callback) {
    const source = language === PSEUDO_LANGUAGE ? SOURCE_LANGUAGE : language;
    const load = loaders[`../../locales/${source}/${namespace}.json`];
    if (!load) {
      callback(new Error(`Missing translation file ${source}/${namespace}`), false);
      return;
    }
    load().then(
      (module) => {
        callback(null, module.default);
      },
      (error: unknown) => {
        callback(error instanceof Error ? error : new Error(String(error)), false);
      },
    );
  },
};

const pseudoProcessor: PostProcessorModule = {
  type: "postProcessor",
  name: "pseudo",
  process: (value: string, _key, _options, translator: { language?: string }) =>
    translator.language === PSEUDO_LANGUAGE ? pseudoLocalize(value) : value,
};

export function isSupportedLanguage(value: string): value is SupportedLanguage {
  return (SUPPORTED_LANGUAGES as readonly string[]).includes(value);
}

/** Picks the first supported language from the user's preferences, or English. */
export function detectLanguage(preferred: readonly string[]): SupportedLanguage {
  for (const tag of preferred) {
    const base = tag.toLowerCase().split("-")[0] ?? "";
    if (isSupportedLanguage(base)) {
      return base;
    }
  }
  return SOURCE_LANGUAGE;
}

/** "system" follows the operating system; the pseudo language exists in development only. */
export type LanguagePreference = "system" | SupportedLanguage | typeof PSEUDO_LANGUAGE;

export function resolveLanguage(preference: LanguagePreference): string {
  if (preference === PSEUDO_LANGUAGE) {
    return import.meta.env.DEV ? PSEUDO_LANGUAGE : SOURCE_LANGUAGE;
  }
  return preference === "system" ? detectLanguage(navigator.languages) : preference;
}

interface LanguageState {
  preference: LanguagePreference;
  setPreference: (preference: LanguagePreference) => void;
}

export const useLanguagePreference = create<LanguageState>()(
  persist(
    (set) => ({
      preference: "system",
      setPreference: (preference) => {
        set({ preference });
        void i18n.changeLanguage(resolveLanguage(preference));
      },
    }),
    { name: "nexora.language", version: 1, partialize: ({ preference }) => ({ preference }) },
  ),
);

export async function initI18n(
  language = resolveLanguage(useLanguagePreference.getState().preference),
) {
  if (!i18n.isInitialized) {
    await i18n
      .use(lazyBackend)
      .use(ICU)
      .use(pseudoProcessor)
      .use(initReactI18next)
      .init({
        lng: language,
        fallbackLng: SOURCE_LANGUAGE,
        supportedLngs: [...SUPPORTED_LANGUAGES, PSEUDO_LANGUAGE],
        ns: NAMESPACES,
        defaultNS: "common",
        postProcess: ["pseudo"],
        interpolation: { escapeValue: false },
        returnNull: false,
        react: { useSuspense: false },
        saveMissing: import.meta.env.DEV,
        missingKeyHandler: (languages, namespace, key) => {
          if (import.meta.env.MODE !== "test") {
            console.warn(`[i18n] missing key ${namespace}:${key} (${languages.join(", ")})`);
          }
        },
      });
    i18n.on("languageChanged", (lng) => {
      document.documentElement.lang = lng;
    });
  } else if (i18n.language !== language) {
    await i18n.changeLanguage(language);
  }
  document.documentElement.lang = i18n.language;
  return i18n;
}

export default i18n;
