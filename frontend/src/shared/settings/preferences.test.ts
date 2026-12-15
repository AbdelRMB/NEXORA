import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { mockEmit, mockSettings, SettingsService } from "@/mocks/bindings";
import { initI18n, useLanguagePreference } from "@/shared/i18n";
import {
  bindPreferences,
  loadPreferences,
  PREFERENCE_KEYS,
  SAVE_DELAY_MS,
} from "@/shared/settings/preferences";
import { makeAccent, useAppearance } from "@/shared/theme/appearance";

beforeEach(async () => {
  await initI18n("en");
  useAppearance.setState({
    theme: "system",
    reduceMotion: false,
    accent: makeAccent("indigo", "#5b5bd6"),
  });
  useLanguagePreference.setState({ preference: "system" });
});

afterEach(() => {
  vi.useRealTimers();
});

describe("preferences", () => {
  it("loads the backend values into the stores", async () => {
    Object.assign(mockSettings, {
      [PREFERENCE_KEYS.theme]: "light",
      [PREFERENCE_KEYS.accent]: "#0f766e",
      [PREFERENCE_KEYS.reduceMotion]: true,
      [PREFERENCE_KEYS.language]: "fr",
    });
    await loadPreferences();
    const { theme, accent, reduceMotion } = useAppearance.getState();
    expect(theme).toBe("light");
    expect(accent).toMatchObject({ id: "teal", color: "#0f766e" });
    expect(reduceMotion).toBe(true);
    expect(useLanguagePreference.getState().preference).toBe("fr");
  });

  it("ignores invalid backend values", async () => {
    Object.assign(mockSettings, {
      [PREFERENCE_KEYS.theme]: "sepia",
      [PREFERENCE_KEYS.accent]: "red",
    });
    await loadPreferences();
    expect(useAppearance.getState().theme).toBe("system");
    expect(useAppearance.getState().accent.color).toBe("#5b5bd6");
  });

  it("saves only the changed values, once, after a delay", async () => {
    await loadPreferences();
    vi.useFakeTimers();
    const set = vi.spyOn(SettingsService, "Set");
    const unbind = bindPreferences();
    useAppearance.getState().setAccent(makeAccent("custom", "#123456"));
    useAppearance.getState().setAccent(makeAccent("custom", "#654321"));
    useAppearance.getState().setTheme("dark");
    expect(set).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(SAVE_DELAY_MS);
    expect(set).toHaveBeenCalledTimes(1);
    expect(set).toHaveBeenCalledWith({
      [PREFERENCE_KEYS.accent]: "#654321",
      [PREFERENCE_KEYS.theme]: "dark",
    });
    unbind();
  });

  it("applies changes made elsewhere without saving them back", async () => {
    await loadPreferences();
    const set = vi.spyOn(SettingsService, "Set");
    const unbind = bindPreferences();
    mockSettings[PREFERENCE_KEYS.theme] = "light";
    mockEmit("settings.changed", { keys: [PREFERENCE_KEYS.theme] });
    await vi.waitFor(() => {
      expect(useAppearance.getState().theme).toBe("light");
    });
    await new Promise((resolve) => setTimeout(resolve, SAVE_DELAY_MS + 50));
    expect(set).not.toHaveBeenCalled();
    unbind();
  });
});
