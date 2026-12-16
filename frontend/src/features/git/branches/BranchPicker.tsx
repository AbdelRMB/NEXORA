import { Command } from "cmdk";
import { Cloud, GitBranch, Plus, Search } from "lucide-react";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { create } from "zustand";

import { fuzzyMatch } from "@/features/projects";
import { Icon, RelativeTime } from "@/shared/ui";

import { useGitBranches } from "../hooks";
import { useBranchActions } from "./useBranchActions";

/** The branch picker (Ctrl+Shift+B) of a project. */
export const useBranchPicker = create<{
  /** The project of the picker; it stays set after closing so that the
   * dialogs opened from the picker (new branch, stash) stay mounted. */
  projectId: string | null;
  open: boolean;
  show: (projectId: string) => void;
  hide: () => void;
}>((set) => ({
  projectId: null,
  open: false,
  show: (projectId) => {
    set({ projectId, open: true });
  },
  hide: () => {
    set({ open: false });
  },
}));

function Picker({ projectId }: { projectId: string }) {
  const { t } = useTranslation();
  const hide = useBranchPicker((s) => s.hide);
  const open = useBranchPicker((s) => s.open);
  const [search, setSearch] = useState("");
  const branches = useGitBranches(projectId);
  const actions = useBranchActions(projectId, branches.data ?? []);
  const results = useMemo(() => {
    const list = branches.data ?? [];
    if (search.trim() === "") return list;
    return list
      .map((b) => ({ b, m: fuzzyMatch(search, b.name) }))
      .filter((x) => x.m !== null)
      .sort((a, b) => (b.m?.score ?? 0) - (a.m?.score ?? 0))
      .map((x) => x.b);
  }, [branches.data, search]);
  return (
    <>
      <Command.Dialog
        open={open}
        onOpenChange={(next) => {
          if (!next) {
            hide();
            setSearch("");
          }
        }}
        label={t("git:picker.label")}
        shouldFilter={false}
        overlayClassName="nx-fade-in fixed inset-0 z-(--nx-z-overlay) bg-black/40"
        contentClassName="nx-pop-in fixed top-[12vh] left-1/2 z-(--nx-z-modal) w-[min(640px,calc(100vw-2rem))] -translate-x-1/2 overflow-hidden rounded-lg border border-border bg-bg-elevated text-fg shadow-lg"
      >
        <div className="border-border flex items-center gap-2 border-b px-3">
          <Icon icon={Search} size="sm" className="text-faint" />
          <Command.Input
            value={search}
            onValueChange={setSearch}
            placeholder={t("git:picker.placeholder")}
            className="h-11 flex-1 bg-transparent text-sm outline-none"
          />
        </div>
        <Command.List className="max-h-[50vh] overflow-auto p-1">
          <Command.Empty className="text-faint p-4 text-center text-sm">
            {t("git:picker.empty")}
          </Command.Empty>
          {results.map((b) => (
            <Command.Item
              key={(b.remote ? "r:" : "l:") + b.name}
              value={(b.remote ? "r:" : "l:") + b.name}
              onSelect={() => {
                hide();
                if (!b.current) actions.checkout(b);
              }}
              className="data-[selected=true]:bg-surface-hover flex h-9 cursor-default items-center gap-2.5 rounded-md px-2 text-sm"
            >
              <Icon icon={b.remote ? Cloud : GitBranch} size="sm" className="text-muted" />
              <span className="truncate font-medium">{b.name}</span>
              {b.current && (
                <span className="text-accent text-xs">{t("git:branches.current")}</span>
              )}
              <span className="text-faint ml-auto text-xs">
                <RelativeTime date={b.date} />
              </span>
            </Command.Item>
          ))}
          {search.trim() !== "" && (
            <Command.Item
              value="create"
              onSelect={() => {
                hide();
                actions.newBranch("", search.trim().replace(/ /g, "-"));
              }}
              className="data-[selected=true]:bg-surface-hover flex h-9 cursor-default items-center gap-2.5 rounded-md px-2 text-sm"
            >
              <Icon icon={Plus} size="sm" className="text-muted" />
              {t("git:picker.create")}
            </Command.Item>
          )}
        </Command.List>
      </Command.Dialog>
      {actions.dialogs}
    </>
  );
}

/** Mounted once by the shell. */
export function BranchPicker() {
  const projectId = useBranchPicker((s) => s.projectId);
  return projectId === null ? null : <Picker key={projectId} projectId={projectId} />;
}
