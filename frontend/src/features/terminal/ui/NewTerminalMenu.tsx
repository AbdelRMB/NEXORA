import { useQuery } from "@tanstack/react-query";
import { Plus, SquareTerminal } from "lucide-react";
import { useTranslation } from "react-i18next";

import { ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { DropdownMenu, IconButton, type MenuEntry } from "@/shared/ui";

import { terminalManager } from "../manager";
import { useShellLabel } from "../shells";

/** New terminal: the default shell, another shell, or a profile. */
export function NewTerminalMenu({ projectId }: { projectId?: string | undefined }) {
  const { t } = useTranslation();
  const shellLabel = useShellLabel();
  const shells = useQuery({
    queryKey: queryKeys.terminal.shells(),
    queryFn: ipc.terminal.shells,
    staleTime: Infinity,
  });
  const profiles = useQuery({
    queryKey: queryKeys.terminal.profiles(projectId ?? ""),
    queryFn: () => ipc.terminal.profiles(projectId ?? ""),
  });
  const usable = (shells.data ?? []).filter((s) => s.errorCode === "");
  const items: MenuEntry[] = [
    {
      kind: "item",
      id: "default",
      icon: SquareTerminal,
      label: t("terminal:new.default"),
      shortcut: "Mod+Shift+T",
      onSelect: () => {
        void terminalManager.open({ projectId });
      },
    },
    { kind: "separator", id: "s1" },
    ...usable.map((shell): MenuEntry => ({
      kind: "item",
      id: `shell-${shell.id}`,
      label: shellLabel(shell),
      onSelect: () => {
        void terminalManager.open({ shellId: shell.id, projectId });
      },
    })),
  ];
  const list = profiles.data ?? [];
  if (list.length > 0) {
    items.push(
      { kind: "separator", id: "s2" },
      { kind: "label", id: "profiles", label: t("terminal:new.profiles") },
    );
    for (const p of list) {
      items.push({
        kind: "item",
        id: `profile-${p.id}`,
        label: p.name,
        onSelect: () => {
          void terminalManager.open({ profileId: p.id, projectId });
        },
      });
    }
  }
  return (
    <DropdownMenu
      trigger={<IconButton size="xs" icon={Plus} label={t("terminal:new.label")} />}
      items={items}
    />
  );
}
