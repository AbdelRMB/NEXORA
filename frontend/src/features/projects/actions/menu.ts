import {
  Archive,
  ArchiveRestore,
  Code,
  Eye,
  EyeOff,
  FolderOpen,
  FolderSearch,
  LocateFixed,
  Plus,
  SquareTerminal,
  Star,
  StarOff,
  Tags,
  Trash2,
  X,
} from "lucide-react";
import { useTranslation } from "react-i18next";

import type { ProjectSummary } from "@/shared/lib/ipc";
import type { MenuEntry } from "@/shared/ui";

import { useProjectCommands, useTags } from "./commands";
import { useProjectDialogs } from "./dialogs-store";

/**
 * Builds the menu of one or several projects (right click, "⋯" button,
 * grid cards). With several projects, only the actions that apply to all
 * of them are offered.
 */
export function useProjectMenu() {
  const { t } = useTranslation();
  const commands = useProjectCommands();
  const tags = useTags();
  const dialogs = useProjectDialogs();

  return (projects: ProjectSummary[]): MenuEntry[] => {
    const first = projects[0];
    if (!first) return [];
    const single = projects.length === 1;
    const present = projects.every(
      (p) => p.status !== "missing" && p.status !== "volume_unavailable",
    );
    const allFavorite = projects.every((p) => p.favorite);
    const entries: MenuEntry[] = [];

    if (single && !present) {
      entries.push({
        kind: "item",
        id: "locate",
        icon: LocateFixed,
        label: t("projects:locate.action"),
        onSelect: () => void commands.locate(first),
      });
    }
    if (present) {
      entries.push(
        {
          kind: "item",
          id: "editor",
          icon: Code,
          label: t("projects:open.editor"),
          shortcut: single ? "Mod+Enter" : undefined,
          onSelect: () => {
            commands.openIn(projects, "editor");
          },
        },
        {
          kind: "item",
          id: "explorer",
          icon: FolderOpen,
          label: t("projects:open.explorer"),
          onSelect: () => {
            commands.openIn(projects, "explorer");
          },
        },
      );
      if (single) {
        entries.push({
          kind: "item",
          id: "terminal",
          icon: SquareTerminal,
          label: t("projects:terminal.action"),
          shortcut: "Mod+`",
          onSelect: () => {
            commands.terminal(first);
          },
        });
      }
      entries.push({ kind: "separator", id: "sep-open" });
    }

    entries.push({
      kind: "item",
      id: "favorite",
      icon: allFavorite ? StarOff : Star,
      label: allFavorite ? t("projects:favoriteAction.remove") : t("projects:favoriteAction.add"),
      shortcut: single ? "F" : undefined,
      onSelect: () => {
        commands.favorite(projects, !allFavorite);
      },
    });
    const tagEntries: MenuEntry[] = (tags.data ?? []).map((tag) => ({
      kind: "checkbox",
      id: `tag-${tag.id}`,
      label: tag.name,
      checked: projects.every((p) => (p.tags ?? []).some((x) => x.id === tag.id)),
      onCheckedChange: (checked: boolean) => {
        commands.tag(projects, tag.id, checked);
      },
    }));
    if (tagEntries.length > 0) tagEntries.push({ kind: "separator", id: "sep-tags" });
    tagEntries.push({
      kind: "item",
      id: "new-tag",
      icon: Plus,
      label: t("projects:tags.new"),
      onSelect: () => {
        dialogs.open("newTag", projects);
      },
    });
    entries.push({
      kind: "sub",
      id: "tags",
      icon: Tags,
      label: t("projects:tags.menu"),
      items: tagEntries,
    });

    const statuses = new Set(projects.map((p) => p.status));
    if (statuses.has("archived") || statuses.has("hidden")) {
      entries.push({
        kind: "item",
        id: "restore",
        icon: statuses.has("archived") ? ArchiveRestore : Eye,
        label: t("projects:statusAction.active"),
        onSelect: () => {
          commands.status(projects, "active");
        },
      });
    }
    if (present && !statuses.has("archived")) {
      entries.push({
        kind: "item",
        id: "archive",
        icon: Archive,
        label: t("projects:statusAction.archived"),
        onSelect: () => {
          commands.status(projects, "archived");
        },
      });
    }
    if (present && !statuses.has("hidden")) {
      entries.push({
        kind: "item",
        id: "hide",
        icon: EyeOff,
        label: t("projects:statusAction.hidden"),
        onSelect: () => {
          commands.status(projects, "hidden");
        },
      });
    }

    entries.push({ kind: "separator", id: "sep-remove" });
    if (single && present) {
      entries.push({
        kind: "item",
        id: "exclude",
        icon: FolderSearch,
        label: t("projects:exclude.action"),
        onSelect: () => {
          commands.exclude(first);
        },
      });
    }
    entries.push({
      kind: "item",
      id: "remove",
      icon: X,
      label: t("projects:remove.action", { count: projects.length }),
      onSelect: () => {
        dialogs.open("remove", projects);
      },
    });
    if (single && present) {
      entries.push({
        kind: "item",
        id: "delete",
        icon: Trash2,
        danger: true,
        label: t("projects:delete.action"),
        onSelect: () => {
          dialogs.openDelete(first);
        },
      });
    }
    return entries;
  };
}
