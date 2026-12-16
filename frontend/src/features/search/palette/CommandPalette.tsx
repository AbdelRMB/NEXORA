import { Command } from "cmdk";
import { Search } from "lucide-react";
import { Dialog } from "radix-ui";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { type Command as AppCommand, useCommandList } from "@/shared/commands";
import { useShortcutList } from "@/shared/shortcuts";
import { Icon, KbdSequence } from "@/shared/ui";

import { scoreCommand } from "./score";
import { usePalette } from "./store";

/**
 * Command palette (Ctrl+K). Phase 01 provides the commands only; Phase 14
 * plugs the search sources (projects, files, notes…).
 */
export function CommandPalette() {
  const { t } = useTranslation();
  const open = usePalette((state) => state.open);
  const setOpen = usePalette((state) => state.setOpen);
  const list = useCommandList();
  const shortcuts = useShortcutList();

  const [search, setSearch] = useState("");

  const change = (next: boolean) => {
    if (!next) setSearch("");
    setOpen(next);
  };

  const groups = new Map<string, AppCommand[]>();
  for (const command of list) {
    groups.set(command.groupKey, [...(groups.get(command.groupKey) ?? []), command]);
  }

  // While searching: one flat list sorted by relevance (groups would hide the order).
  const results = search.trim()
    ? list
        .map((command) => ({
          command,
          score: scoreCommand(
            [t(command.titleKey, command.titleParams ?? {}), ...(command.keywords ?? [])],
            search,
          ),
        }))
        .filter(({ score }) => score > 0)
        .sort((a, b) => b.score - a.score)
        .map(({ command }) => command)
    : null;

  const run = (command: AppCommand) => {
    change(false);
    // Let the dialog close and restore the focus before the command runs.
    requestAnimationFrame(() => {
      command.run();
    });
  };

  const renderItem = (command: AppCommand) => {
    const title = t(command.titleKey, command.titleParams ?? {});
    const keys = shortcuts.find((s) => s.id === command.shortcutId)?.keys;
    return (
      <Command.Item
        key={command.id}
        value={command.id}
        onSelect={() => {
          run(command);
        }}
        className="data-[selected=true]:bg-surface-hover flex h-8 cursor-default items-center gap-2.5 rounded-md px-2 text-sm"
      >
        {command.icon && <Icon icon={command.icon} size="sm" className="text-muted" />}
        <span className="flex-1 truncate">{title}</span>
        {keys && <KbdSequence keys={keys} />}
      </Command.Item>
    );
  };

  return (
    <Command.Dialog
      open={open}
      onOpenChange={change}
      label={t("commands:palette.label")}
      loop
      shouldFilter={false}
      overlayClassName="nx-fade-in fixed inset-0 z-(--nx-z-overlay) bg-black/40"
      contentClassName="nx-pop-in fixed top-[12vh] left-1/2 z-(--nx-z-modal) w-[min(640px,calc(100vw-2rem))] -translate-x-1/2 overflow-hidden rounded-lg border border-border bg-bg-elevated text-fg shadow-lg"
    >
      <Dialog.Title className="sr-only">{t("commands:palette.label")}</Dialog.Title>
      <div className="border-border flex items-center gap-2 border-b px-3">
        <Icon icon={Search} size="md" className="text-faint" />
        <Command.Input
          value={search}
          onValueChange={setSearch}
          placeholder={t("commands:palette.placeholder")}
          className="placeholder:text-faint h-11 flex-1 bg-transparent text-base outline-none focus-visible:outline-none"
        />
      </div>
      <Command.List className="max-h-[min(420px,60vh)] overflow-y-auto p-1">
        <Command.Empty className="text-faint px-3 py-6 text-center text-sm">
          {t("commands:palette.empty")}
        </Command.Empty>
        {results
          ? results.map((command) => renderItem(command))
          : [...groups].map(([groupKey, items]) => (
              <Command.Group
                key={groupKey}
                heading={t(groupKey)}
                className="[&_[cmdk-group-heading]]:text-faint [&_[cmdk-group-heading]]:px-2 [&_[cmdk-group-heading]]:pt-2 [&_[cmdk-group-heading]]:pb-1 [&_[cmdk-group-heading]]:text-xs [&_[cmdk-group-heading]]:font-medium"
              >
                {items.map((command) => renderItem(command))}
              </Command.Group>
            ))}
      </Command.List>
    </Command.Dialog>
  );
}
