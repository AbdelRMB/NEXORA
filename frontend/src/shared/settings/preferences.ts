// Interface preferences (language, theme, accent, motion) are settings of
// the backend, which is the source of truth. The zustand stores keep a copy
// in localStorage so that public/theme-init.js can apply the theme before the
// first render.
import { type LanguagePreference, useLanguagePreference } from "@/shared/i18n";
import { onBackendEvent } from "@/shared/lib/events";
import { ipc, type SettingValues } from "@/shared/lib/ipc";
import {
  ACCENT_PRESETS,
  makeAccent,
  type ThemePreference,
  useAppearance,
} from "@/shared/theme/appearance";
import { isHexColor } from "@/shared/theme/color";

export const PREFERENCE_KEYS = {
  language: "general.language",
  theme: "appearance.theme",
  accent: "appearance.accent",
  reduceMotion: "appearance.reduceMotion",
} as const;

const THEMES = new Set<string>(["system", "dark", "light"]);
const LANGUAGES = new Set<string>(["system", "en", "fr", "en-XA"]);

/** Delay before saving, so that dragging a colour picker sends one write. */
export const SAVE_DELAY_MS = 300;

/** Current preferences as setting values. */
export function currentPreferences(): SettingValues {
  const { theme, accent, reduceMotion } = useAppearance.getState();
  return {
    [PREFERENCE_KEYS.language]: useLanguagePreference.getState().preference,
    [PREFERENCE_KEYS.theme]: theme,
    [PREFERENCE_KEYS.accent]: accent.color,
    [PREFERENCE_KEYS.reduceMotion]: reduceMotion,
  };
}

/**
 * Applies backend values to the stores. `live` switches the language at
 * once; before i18n is initialised only the preference is stored.
 */
export function applyPreferences(values: SettingValues, live: boolean): void {
  const appearance = useAppearance.getState();
  const theme = values[PREFERENCE_KEYS.theme];
  if (typeof theme === "string" && THEMES.has(theme) && theme !== appearance.theme) {
    appearance.setTheme(theme as ThemePreference);
  }
  const color = values[PREFERENCE_KEYS.accent];
  if (
    typeof color === "string" &&
    isHexColor(color) &&
    color.toLowerCase() !== appearance.accent.color
  ) {
    const preset = ACCENT_PRESETS.find((p) => p.color === color.toLowerCase());
    appearance.setAccent(makeAccent(preset?.id ?? "custom", color));
  }
  const reduceMotion = values[PREFERENCE_KEYS.reduceMotion];
  if (typeof reduceMotion === "boolean" && reduceMotion !== appearance.reduceMotion) {
    appearance.setReduceMotion(reduceMotion);
  }
  const language = values[PREFERENCE_KEYS.language];
  const languageStore = useLanguagePreference.getState();
  if (
    typeof language === "string" &&
    LANGUAGES.has(language) &&
    language !== languageStore.preference
  ) {
    if (live) languageStore.setPreference(language as LanguagePreference);
    else useLanguagePreference.setState({ preference: language as LanguagePreference });
  }
}

function changed(next: SettingValues, previous: SettingValues): SettingValues {
  const diff: SettingValues = {};
  for (const [key, value] of Object.entries(next)) {
    if (previous[key] !== value) diff[key] = value;
  }
  return diff;
}

let synced: SettingValues = {};

/**
 * Reads the preferences from the backend before the first render. When the
 * backend cannot answer, the cached values stay in use.
 */
export async function loadPreferences(): Promise<void> {
  try {
    const values = await ipc.settings.getAll();
    applyPreferences(values, false);
  } catch (error) {
    void ipc.app.log("warn", `preferences not loaded: ${String(error)}`);
  }
  synced = currentPreferences();
}

/**
 * Saves preference changes to the backend and applies changes made
 * elsewhere (another window, a reset). Returns a cleanup function.
 */
export function bindPreferences(): () => void {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const save = () => {
    clearTimeout(timer);
    timer = setTimeout(() => {
      const next = currentPreferences();
      const diff = changed(next, synced);
      if (Object.keys(diff).length === 0) return;
      synced = next;
      ipc.settings.set(diff).catch((error: unknown) => {
        void ipc.app.log("error", `preferences not saved: ${String(error)}`);
      });
    }, SAVE_DELAY_MS);
  };
  const unsubscribeAppearance = useAppearance.subscribe(save);
  const unsubscribeLanguage = useLanguagePreference.subscribe(save);
  const unsubscribeEvents = onBackendEvent("settings.changed", ({ keys }) => {
    const ours = Object.values(PREFERENCE_KEYS) as string[];
    if (!keys?.some((key) => ours.includes(key))) return;
    void ipc.settings.getAll().then((values) => {
      applyPreferences(values, true);
      synced = currentPreferences();
    });
  });
  return () => {
    clearTimeout(timer);
    unsubscribeAppearance();
    unsubscribeLanguage();
    unsubscribeEvents();
  };
}
