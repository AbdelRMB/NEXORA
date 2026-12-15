import { useTranslation } from "react-i18next";

import { useShellDialog } from "@/app/layout/layout-store";
import { type ShortcutScope, useShortcutList } from "@/shared/shortcuts";
import { Dialog, KbdSequence } from "@/shared/ui";

const SCOPES: { scope: ShortcutScope; titleKey: string }[] = [
  { scope: "global", titleKey: "shell:shortcutsHelp.global" },
  { scope: "view", titleKey: "shell:shortcutsHelp.view" },
  { scope: "terminal", titleKey: "shell:shortcutsHelp.terminal" },
  { scope: "dialog", titleKey: "shell:shortcutsHelp.dialog" },
];

/** Lists every registered shortcut by scope. */
export function ShortcutsHelp() {
  const { t } = useTranslation();
  const open = useShellDialog((state) => state.open === "shortcuts");
  const setOpen = useShellDialog((state) => state.setOpen);
  const list = useShortcutList();
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        setOpen(next ? "shortcuts" : null);
      }}
      title={t("shell:shortcutsHelp.title")}
      size="md"
    >
      <div className="flex flex-col gap-4">
        {SCOPES.map(({ scope, titleKey }) => {
          const entries = list
            .filter((shortcut) => shortcut.scope === scope)
            .map((shortcut) => ({ ...shortcut, label: t(shortcut.labelKey) }))
            .sort((a, b) => a.label.localeCompare(b.label));
          if (entries.length === 0) return null;
          return (
            <section key={scope}>
              <h3 className="text-faint mb-1 text-xs font-semibold">{t(titleKey)}</h3>
              <dl className="divide-border divide-y">
                {entries.map((entry) => (
                  <div
                    key={entry.id}
                    className="flex h-8 items-center justify-between gap-4 text-sm"
                  >
                    <dt>{entry.label}</dt>
                    <dd>
                      <KbdSequence keys={entry.keys} />
                    </dd>
                  </div>
                ))}
              </dl>
            </section>
          );
        })}
      </div>
    </Dialog>
  );
}
