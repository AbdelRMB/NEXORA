import { Command } from "cmdk";
import { FolderGit2, Search } from "lucide-react";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { create } from "zustand";

import { Icon, TechIcon } from "@/shared/ui";

import { useProjectCommands } from "./actions/commands";
import { EMPTY_CRITERIA, filterProjects, sortRows } from "./catalog";
import { useProjectPages } from "./hooks";
import { Highlight } from "./list/Highlight";
import { shortPath } from "./path";

/** Whether "Go to project" (Ctrl+P) is open. */
export const useGoToProject = create<{ open: boolean; setOpen: (open: boolean) => void }>(
  (set) => ({
    open: false,
    setOpen: (open) => {
      set({ open });
    },
  }),
);

const MAX_RESULTS = 50;

/** "Go to project": fuzzy search over the catalogue, Enter opens. */
export function GoToProject() {
  const { t } = useTranslation();
  const open = useGoToProject((s) => s.open);
  const setOpen = useGoToProject((s) => s.setOpen);
  const [search, setSearch] = useState("");
  const commands = useProjectCommands();
  const pages = useProjectPages({});
  const results = useMemo(() => {
    const projects = pages.data?.pages.flatMap((p) => p.items) ?? [];
    // No "recent" filter here: the time does not matter.
    const rows = filterProjects(projects, { ...EMPTY_CRITERIA, text: search }, 0);
    return sortRows(rows, { key: "opened", descending: true }, search.trim() !== "").slice(
      0,
      MAX_RESULTS,
    );
  }, [pages.data, search]);
  const change = (next: boolean) => {
    if (!next) setSearch("");
    setOpen(next);
  };
  return (
    <Command.Dialog
      open={open}
      onOpenChange={change}
      label={t("projects:goTo.label")}
      shouldFilter={false}
      overlayClassName="nx-fade-in fixed inset-0 z-(--nx-z-overlay) bg-black/40"
      contentClassName="nx-pop-in fixed top-[12vh] left-1/2 z-(--nx-z-modal) w-[min(640px,calc(100vw-2rem))] -translate-x-1/2 overflow-hidden rounded-lg border border-border bg-bg-elevated text-fg shadow-lg"
    >
      <div className="border-border flex items-center gap-2 border-b px-3">
        <Icon icon={Search} size="sm" className="text-faint" />
        <Command.Input
          value={search}
          onValueChange={setSearch}
          placeholder={t("projects:goTo.placeholder")}
          className="h-11 flex-1 bg-transparent text-sm outline-none"
        />
      </div>
      <Command.List className="max-h-[50vh] overflow-auto p-1">
        <Command.Empty className="text-faint p-4 text-center text-sm">
          {t("projects:noResult")}
        </Command.Empty>
        {results.map(({ project, match }) => (
          <Command.Item
            key={project.id}
            value={project.id}
            onSelect={() => {
              change(false);
              commands.open(project);
            }}
            className="data-[selected=true]:bg-surface-hover flex h-9 cursor-default items-center gap-2.5 rounded-md px-2 text-sm"
          >
            {project.language ? (
              <TechIcon technology={project.language} size="sm" />
            ) : (
              <Icon icon={FolderGit2} size="sm" className="text-muted" />
            )}
            <span className="truncate font-medium">
              <Highlight text={project.title} indices={match.title} />
            </span>
            <span className="text-faint ml-auto truncate font-mono text-xs">
              {shortPath(project.path)}
            </span>
          </Command.Item>
        ))}
      </Command.List>
    </Command.Dialog>
  );
}
