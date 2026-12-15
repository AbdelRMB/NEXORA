import { Check, Monitor, Moon, Sun } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { SettingsSection } from "@/app/views/settings/SettingsLayout";
import {
  ACCENT_PRESETS,
  makeAccent,
  type ThemePreference,
  useAppearance,
} from "@/shared/theme/appearance";
import { isHexColor } from "@/shared/theme/color";
import { terminalTheme } from "@/shared/theme/terminal";
import { cn, Icon, Input, SegmentedControl, Switch } from "@/shared/ui";

const PRESET_LABELS: Record<string, string> = {
  indigo: "settings:appearance.accents.indigo",
  blue: "settings:appearance.accents.blue",
  teal: "settings:appearance.accents.teal",
  green: "settings:appearance.accents.green",
  orange: "settings:appearance.accents.orange",
  pink: "settings:appearance.accents.pink",
};

function AccentPicker() {
  const { t } = useTranslation();
  const accent = useAppearance((state) => state.accent);
  const setAccent = useAppearance((state) => state.setAccent);
  const [custom, setCustom] = useState(accent.id === "custom" ? accent.color : "");

  return (
    <div
      className="flex flex-wrap items-center gap-2"
      role="radiogroup"
      aria-label={t("settings:appearance.accent")}
    >
      {ACCENT_PRESETS.map((preset) => {
        const selected = accent.id === preset.id;
        return (
          <button
            key={preset.id}
            type="button"
            role="radio"
            aria-checked={selected}
            aria-label={t(PRESET_LABELS[preset.id] ?? "")}
            title={t(PRESET_LABELS[preset.id] ?? "")}
            onClick={() => {
              setAccent(makeAccent(preset.id, preset.color));
            }}
            className={cn(
              "flex size-6 items-center justify-center rounded-full text-white ring-offset-2 ring-offset-bg",
              selected && "ring-2 ring-[var(--nx-text)]",
            )}
            style={{ background: preset.color }}
          >
            {selected && <Icon icon={Check} size="xs" />}
          </button>
        );
      })}
      <span className="bg-border mx-1 h-5 w-px" />
      <label className="flex items-center gap-2 text-sm">
        <input
          type="color"
          value={isHexColor(custom) ? custom : accent.color}
          aria-label={t("settings:appearance.customAccent")}
          onChange={(event) => {
            setCustom(event.target.value);
            setAccent(makeAccent("custom", event.target.value));
          }}
          className="border-border size-6 cursor-pointer rounded-full border bg-transparent p-0"
        />
        <Input
          value={custom}
          placeholder={t("settings:appearance.customAccentPlaceholder")}
          aria-label={t("settings:appearance.customAccent")}
          className="w-28 font-mono"
          onChange={(event) => {
            const value = event.target.value.trim();
            setCustom(value);
            if (isHexColor(value)) setAccent(makeAccent("custom", value));
          }}
        />
      </label>
    </div>
  );
}

function TerminalPreview() {
  const { t } = useTranslation();
  // Re-rendered (and the colours read again) when the theme or accent changes.
  const signature = useAppearance((state) => `${state.theme} ${state.accent.color}`);
  const colors = terminalTheme();
  return (
    <div
      key={signature}
      aria-label={t("settings:appearance.terminalPreview")}
      role="img"
      className="border-border flex w-fit gap-1 rounded-md border p-2"
      style={{ background: colors.background }}
    >
      {colors.ansi.map((color, i) => (
        <span key={i} className="size-4 rounded-sm" style={{ background: color }} />
      ))}
    </div>
  );
}

export function AppearanceSettings() {
  const { t } = useTranslation();
  const theme = useAppearance((state) => state.theme);
  const setTheme = useAppearance((state) => state.setTheme);
  const reduceMotion = useAppearance((state) => state.reduceMotion);
  const setReduceMotion = useAppearance((state) => state.setReduceMotion);
  const themes: { value: ThemePreference; label: string; icon: typeof Sun }[] = [
    { value: "system", label: t("settings:appearance.themeSystem"), icon: Monitor },
    { value: "dark", label: t("settings:appearance.themeDark"), icon: Moon },
    { value: "light", label: t("settings:appearance.themeLight"), icon: Sun },
  ];
  return (
    <>
      <SettingsSection
        title={t("settings:appearance.theme")}
        description={t("settings:appearance.themeDescription")}
      >
        <SegmentedControl
          label={t("settings:appearance.theme")}
          value={theme}
          onValueChange={setTheme}
          options={themes}
        />
      </SettingsSection>
      <SettingsSection
        title={t("settings:appearance.accent")}
        description={t("settings:appearance.accentDescription")}
      >
        <AccentPicker />
      </SettingsSection>
      <SettingsSection title={t("settings:appearance.motion")}>
        <Switch
          label={t("settings:appearance.reduceMotion")}
          description={t("settings:appearance.reduceMotionDescription")}
          checked={reduceMotion}
          onCheckedChange={setReduceMotion}
        />
      </SettingsSection>
      <SettingsSection
        title={t("settings:appearance.terminal")}
        description={t("settings:appearance.terminalDescription")}
      >
        <TerminalPreview />
      </SettingsSection>
    </>
  );
}
