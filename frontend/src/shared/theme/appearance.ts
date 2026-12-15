import { create } from "zustand";
import { persist } from "zustand/middleware";

import { isHexColor, readableForeground } from "@/shared/theme/color";

export type ThemePreference = "system" | "dark" | "light";
export type ResolvedTheme = "dark" | "light";

export const ACCENT_PRESETS = [
  { id: "indigo", color: "#5b5bd6" },
  { id: "blue", color: "#2563eb" },
  { id: "teal", color: "#0f766e" },
  { id: "green", color: "#15803d" },
  { id: "orange", color: "#c2410c" },
  { id: "pink", color: "#be185d" },
] as const;

export type AccentPresetId = (typeof ACCENT_PRESETS)[number]["id"];

export interface Accent {
  /** A preset id, or "custom". */
  id: AccentPresetId | "custom";
  color: string;
  /** Text colour used on top of the accent. */
  fg: string;
}

export function makeAccent(id: Accent["id"], color: string): Accent {
  if (!isHexColor(color)) {
    throw new Error(`Invalid accent colour: ${color}`);
  }
  return { id, color: color.toLowerCase(), fg: readableForeground(color) };
}

const DEFAULT_ACCENT = makeAccent("indigo", ACCENT_PRESETS[0].color);

interface AppearanceState {
  theme: ThemePreference;
  accent: Accent;
  /** Disables the transitions of the interface. */
  reduceMotion: boolean;
  setTheme: (theme: ThemePreference) => void;
  setAccent: (accent: Accent) => void;
  setReduceMotion: (reduceMotion: boolean) => void;
}

/** Persisted under "nexora.appearance", also read by public/theme-init.js. */
export const useAppearance = create<AppearanceState>()(
  persist(
    (set) => ({
      theme: "system",
      accent: DEFAULT_ACCENT,
      reduceMotion: false,
      setTheme: (theme) => {
        set({ theme });
      },
      setAccent: (accent) => {
        set({ accent });
      },
      setReduceMotion: (reduceMotion) => {
        set({ reduceMotion });
      },
    }),
    {
      name: "nexora.appearance",
      version: 1,
      partialize: ({ theme, accent, reduceMotion }) => ({ theme, accent, reduceMotion }),
    },
  ),
);

const lightQuery = () => window.matchMedia("(prefers-color-scheme: light)");

export function resolveTheme(preference: ThemePreference, systemIsLight: boolean): ResolvedTheme {
  if (preference === "system") {
    return systemIsLight ? "light" : "dark";
  }
  return preference;
}

/** Writes the theme and accent to the document root. */
export function applyAppearance(
  state: Pick<AppearanceState, "theme" | "accent" | "reduceMotion">,
): void {
  const root = document.documentElement;
  root.dataset.theme = resolveTheme(state.theme, lightQuery().matches);
  if (state.reduceMotion) root.dataset.motion = "reduced";
  else delete root.dataset.motion;
  root.style.setProperty("--nx-accent", state.accent.color);
  root.style.setProperty("--nx-accent-fg", state.accent.fg);
}

/**
 * Keeps the document in sync with the store and with the operating system
 * theme. Returns a cleanup function.
 */
export function bindAppearance(): () => void {
  applyAppearance(useAppearance.getState());
  const unsubscribe = useAppearance.subscribe(applyAppearance);
  const query = lightQuery();
  const onSystemChange = () => {
    applyAppearance(useAppearance.getState());
  };
  query.addEventListener("change", onSystemChange);
  return () => {
    unsubscribe();
    query.removeEventListener("change", onSystemChange);
  };
}
