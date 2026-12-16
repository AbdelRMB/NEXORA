import {
  Code,
  EyeOff,
  FileCheck2,
  FolderTree,
  History,
  List,
  Minus,
  Plus,
  Undo2,
} from "lucide-react";
import { type DragEvent, type KeyboardEvent, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { type GitStatus, ipc } from "@/shared/lib/ipc";
import {
  cn,
  ConfirmDialog,
  ContextMenu,
  EmptyState,
  IconButton,
  type MenuEntry,
  SearchInput,
  toast,
  useAppErrorHandler,
} from "@/shared/ui";

import { useGitMutation } from "../hooks";
import { type ChangeItem, itemsOf, type Section, SECTIONS, splitPath, toneOf } from "./model";

const TONES: Record<ReturnType<typeof toneOf>, string> = {
  success: "text-success",
  warning: "text-warning",
  danger: "text-danger",
  info: "text-info",
  neutral: "text-muted",
};

const DRAG_TYPE = "application/x-nexora-git-paths";

export interface ChangesPanelProps {
  projectId: string;
  status: GitStatus;
  /** The file whose diff is shown. */
  active: ChangeItem | null;
  onActiveChange: (item: ChangeItem | null) => void;
  /** Shows the history of a file. */
  onHistory?: (path: string) => void;
}

/**
 * Changed files by section (conflicts, staged, changes, untracked): multiple
 * selection, Space stages or unstages, Delete discards (with a
 * confirmation), files can be dragged to "Staged".
 */
export function ChangesPanel({
  projectId,
  status,
  active,
  onActiveChange,
  onHistory,
}: ChangesPanelProps) {
  const { t } = useTranslation();
  const [filter, setFilter] = useState("");
  const [tree, setTree] = useState(false);
  const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
  const [anchor, setAnchor] = useState<string | null>(null);
  const [discarding, setDiscarding] = useState<ChangeItem[] | null>(null);
  const items = useMemo(() => itemsOf(status.entries ?? [], filter), [status.entries, filter]);
  const bySection = useMemo(() => {
    const map = new Map<Section, ChangeItem[]>(SECTIONS.map((s) => [s, []]));
    for (const item of items) map.get(item.section)?.push(item);
    for (const list of map.values()) list.sort((a, b) => a.entry.path.localeCompare(b.entry.path));
    return map;
  }, [items]);
  const ordered = useMemo(() => SECTIONS.flatMap((s) => bySection.get(s) ?? []), [bySection]);

  const stage = useGitMutation(projectId, (paths: string[]) => ipc.git.stage(projectId, paths));
  const unstage = useGitMutation(projectId, (paths: string[]) => ipc.git.unstage(projectId, paths));
  const stageAll = useGitMutation(projectId, () => ipc.git.stageAll(projectId));
  const onError = useAppErrorHandler();
  const resolve = useGitMutation(projectId, (v: { path: string; side: "ours" | "theirs" }) =>
    ipc.git.resolveConflict(projectId, v.path, v.side),
  );
  const ignore = useGitMutation(
    projectId,
    (pattern: string) => ipc.git.ignore(projectId, pattern),
    {
      onSuccess: (_, pattern) => toast.success(t("git:changes.ignored", { pattern })),
    },
  );
  const discard = useGitMutation(projectId, (list: ChangeItem[]) =>
    ipc.git.discard(
      projectId,
      list.filter((i) => i.section === "changes").map((i) => i.entry.path),
      list.filter((i) => i.section === "untracked").map((i) => i.entry.path),
      false,
    ),
  );

  const selection = (fallback: ChangeItem): ChangeItem[] =>
    selected.has(fallback.key) ? ordered.filter((i) => selected.has(i.key)) : [fallback];
  const paths = (list: ChangeItem[]) => [...new Set(list.map((i) => i.entry.path))];
  const toggleStage = (list: ChangeItem[]) => {
    const staged = list.filter((i) => i.section === "staged");
    const others = list.filter((i) => i.section !== "staged");
    if (others.length > 0) stage.mutate(paths(others));
    if (staged.length > 0) unstage.mutate(paths(staged));
  };
  const askDiscard = (list: ChangeItem[]) => {
    const discardable = list.filter((i) => i.section === "changes" || i.section === "untracked");
    if (discardable.length > 0) setDiscarding(discardable);
  };

  const click = (item: ChangeItem, event: React.MouseEvent) => {
    if (event.shiftKey && anchor !== null) {
      const from = ordered.findIndex((i) => i.key === anchor);
      const to = ordered.findIndex((i) => i.key === item.key);
      const [a, b] = from < to ? [from, to] : [to, from];
      setSelected(new Set(ordered.slice(a, b + 1).map((i) => i.key)));
    } else if (event.ctrlKey || event.metaKey) {
      const next = new Set(selected);
      if (next.has(item.key)) next.delete(item.key);
      else next.add(item.key);
      setSelected(next);
      setAnchor(item.key);
    } else {
      setSelected(new Set([item.key]));
      setAnchor(item.key);
    }
    onActiveChange(item);
  };

  const keyDown = (item: ChangeItem, event: KeyboardEvent) => {
    const index = ordered.findIndex((i) => i.key === item.key);
    if (event.key === " ") {
      event.preventDefault();
      toggleStage(selection(item));
    } else if (event.key === "Delete") {
      event.preventDefault();
      askDiscard(selection(item));
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const next = ordered[index + (event.key === "ArrowDown" ? 1 : -1)];
      if (next) {
        setSelected(new Set([next.key]));
        setAnchor(next.key);
        onActiveChange(next);
        document.getElementById(rowId(next))?.focus();
      }
    }
  };

  const menu = (item: ChangeItem): MenuEntry[] => {
    const list = selection(item);
    const entries: MenuEntry[] = [];
    if (list.some((i) => i.section !== "staged")) {
      entries.push({
        kind: "item",
        id: "stage",
        icon: Plus,
        label: t("git:changes.stage"),
        shortcut: "Space",
        onSelect: () => {
          stage.mutate(paths(list.filter((i) => i.section !== "staged")));
        },
      });
    }
    if (list.some((i) => i.section === "staged")) {
      entries.push({
        kind: "item",
        id: "unstage",
        icon: Minus,
        label: t("git:changes.unstage"),
        shortcut: "Space",
        onSelect: () => {
          unstage.mutate(paths(list.filter((i) => i.section === "staged")));
        },
      });
    }
    if (item.section === "conflicts" && list.length === 1) {
      entries.push(
        {
          kind: "item",
          id: "ours",
          label: t("git:conflicts.ours"),
          onSelect: () => {
            resolve.mutate({ path: item.entry.path, side: "ours" });
          },
        },
        {
          kind: "item",
          id: "theirs",
          label: t("git:conflicts.theirs"),
          onSelect: () => {
            resolve.mutate({ path: item.entry.path, side: "theirs" });
          },
        },
      );
    }
    if (list.length === 1) {
      entries.push({
        kind: "item",
        id: "editor",
        icon: Code,
        label: t("git:changes.openInEditor"),
        onSelect: () => {
          void ipc.projects.openFile(projectId, item.entry.path).catch(onError);
        },
      });
    }
    if (list.length === 1 && (item.section === "untracked" || item.section === "changes")) {
      const ext = extensionPattern(item.entry.path);
      entries.push({
        kind: "item",
        id: "ignore",
        icon: EyeOff,
        label: t("git:changes.ignoreFile"),
        onSelect: () => {
          ignore.mutate(item.entry.path);
        },
      });
      if (ext) {
        entries.push({
          kind: "item",
          id: "ignoreExt",
          label: t("git:changes.ignoreExtension", { pattern: ext }),
          onSelect: () => {
            ignore.mutate(ext);
          },
        });
      }
    }
    if (onHistory && list.length === 1 && item.section !== "untracked") {
      entries.push({
        kind: "item",
        id: "history",
        icon: History,
        label: t("git:changes.history"),
        onSelect: () => {
          onHistory(item.entry.path);
        },
      });
    }
    if (list.some((i) => i.section === "changes" || i.section === "untracked")) {
      entries.push({ kind: "separator", id: "sep" });
      entries.push({
        kind: "item",
        id: "discard",
        icon: Undo2,
        danger: true,
        label: t("git:changes.discard", { count: list.length }),
        shortcut: "Delete",
        onSelect: () => {
          askDiscard(list);
        },
      });
    }
    return entries;
  };

  const drop = (section: Section) => (event: DragEvent) => {
    const raw = event.dataTransfer.getData(DRAG_TYPE);
    if (raw === "") return;
    event.preventDefault();
    const dragged = ordered.filter((i) => (JSON.parse(raw) as string[]).includes(i.key));
    if (section === "staged") stage.mutate(paths(dragged.filter((i) => i.section !== "staged")));
    else unstage.mutate(paths(dragged.filter((i) => i.section === "staged")));
  };

  const row = (item: ChangeItem, indent = false) => {
    const [dir, name] = splitPath(item.entry.path);
    const isSelected = selected.has(item.key);
    return (
      <ContextMenu key={item.key} items={menu(item)}>
        <div
          id={rowId(item)}
          role="option"
          aria-selected={isSelected}
          tabIndex={active?.key === item.key || (active === null && item === ordered[0]) ? 0 : -1}
          draggable
          onDragStart={(event) => {
            event.dataTransfer.setData(
              DRAG_TYPE,
              JSON.stringify(selection(item).map((i) => i.key)),
            );
          }}
          onClick={(event) => {
            click(item, event);
          }}
          onKeyDown={(event) => {
            keyDown(item, event);
          }}
          onContextMenu={() => {
            if (!selected.has(item.key)) {
              setSelected(new Set([item.key]));
              onActiveChange(item);
            }
          }}
          className={cn(
            "group hover:bg-surface-hover flex h-7 cursor-default items-center gap-2 px-2 text-sm outline-none focus-visible:ring-1 focus-visible:ring-accent",
            isSelected && "bg-accent/15",
            indent && "pl-6",
          )}
        >
          <span
            className={cn(
              "w-3 shrink-0 text-center font-mono text-xs font-semibold",
              TONES[toneOf(item.letter)],
            )}
            title={t(`git:letters.${item.letter === "?" ? "untracked" : item.letter}`)}
          >
            {item.letter}
          </span>
          <span className="min-w-0 flex-1 truncate" title={item.entry.path}>
            {item.entry.origPath !== "" && item.section !== "untracked" ? (
              <>
                <span className="text-muted">{item.entry.origPath}</span>
                {" → "}
                {name}
              </>
            ) : (
              <>
                {name}
                {!tree && dir !== "" && <span className="text-faint ml-1.5 text-xs">{dir}</span>}
              </>
            )}
          </span>
          <IconButton
            size="xs"
            tooltip={false}
            icon={item.section === "staged" ? Minus : Plus}
            label={
              item.section === "staged"
                ? t("git:changes.unstageFile", { path: item.entry.path })
                : t("git:changes.stageFile", { path: item.entry.path })
            }
            className="opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
            onClick={(event) => {
              event.stopPropagation();
              toggleStage([item]);
            }}
          />
        </div>
      </ContextMenu>
    );
  };

  const sectionRows = (list: ChangeItem[]) => {
    if (!tree) return list.map((item) => row(item));
    const groups = new Map<string, ChangeItem[]>();
    for (const item of list) {
      const dir = splitPath(item.entry.path)[0];
      groups.set(dir, [...(groups.get(dir) ?? []), item]);
    }
    return [...groups.entries()].map(([dir, group]) => (
      <div key={dir} role="group" aria-label={dir === "" ? t("git:changes.root") : dir}>
        {dir !== "" && (
          <div className="text-muted flex h-6 items-center gap-1 px-2 text-xs">
            <FolderTree aria-hidden className="size-3" />
            {dir}
          </div>
        )}
        {group.map((item) => row(item, dir !== ""))}
      </div>
    ));
  };

  const total = (status.entries ?? []).length;
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex items-center gap-1 p-2">
        <SearchInput
          value={filter}
          onValueChange={setFilter}
          placeholder={t("git:changes.filter")}
          aria-label={t("git:changes.filter")}
          className="flex-1"
        />
        <IconButton
          size="xs"
          icon={tree ? List : FolderTree}
          label={tree ? t("git:changes.asList") : t("git:changes.asTree")}
          onClick={() => {
            setTree(!tree);
          }}
        />
      </div>
      {total === 0 ? (
        <EmptyState icon={FileCheck2} title={t("git:changes.clean")} className="flex-1" />
      ) : (
        <div
          role="listbox"
          aria-multiselectable
          aria-label={t("git:changes.label")}
          className="min-h-0 flex-1 overflow-auto pb-2"
        >
          {SECTIONS.map((section) => {
            const list = bySection.get(section) ?? [];
            if (list.length === 0 && section !== "staged") return null;
            return (
              <section
                key={section}
                aria-label={t(`git:changes.sections.${section}`)}
                onDragOver={(event) => {
                  if (event.dataTransfer.types.includes(DRAG_TYPE)) event.preventDefault();
                }}
                onDrop={drop(section)}
              >
                <header className="text-muted flex h-7 items-center gap-1 px-2 text-xs font-semibold">
                  <span className="flex-1">
                    {t(`git:changes.sections.${section}`)}
                    <span className="text-faint ml-1.5 font-normal">{list.length}</span>
                  </span>
                  {section === "staged" && list.length > 0 && (
                    <IconButton
                      size="xs"
                      icon={Minus}
                      label={t("git:changes.unstageAll")}
                      onClick={() => {
                        unstage.mutate(paths(list));
                      }}
                    />
                  )}
                  {section !== "staged" && (
                    <IconButton
                      size="xs"
                      icon={Plus}
                      label={t("git:changes.stageSection", {
                        section: t(`git:changes.sections.${section}`),
                      })}
                      onClick={() => {
                        stage.mutate(paths(list));
                      }}
                    />
                  )}
                </header>
                {list.length === 0 ? (
                  <p className="text-faint border-border mx-2 mb-1 rounded border border-dashed px-2 py-1.5 text-xs">
                    {t("git:changes.dropHere")}
                  </p>
                ) : (
                  sectionRows(list)
                )}
              </section>
            );
          })}
          {(bySection.get("changes")?.length ?? 0) + (bySection.get("untracked")?.length ?? 0) >
            1 && (
            <div className="px-2 pt-1">
              <button
                type="button"
                className="text-accent text-xs hover:underline"
                onClick={() => {
                  stageAll.mutate();
                }}
              >
                {t("git:changes.stageEverything")}
              </button>
            </div>
          )}
        </div>
      )}
      <ConfirmDialog
        open={discarding !== null}
        onOpenChange={(open) => {
          if (!open) setDiscarding(null);
        }}
        title={t("git:discard.title", { count: discarding?.length ?? 0 })}
        description={t("git:discard.description")}
        consequences={[
          ...(discarding ?? [])
            .slice(0, 8)
            .map((i) =>
              i.section === "untracked"
                ? t("git:discard.untracked", { path: i.entry.path })
                : t("git:discard.tracked", { path: i.entry.path }),
            ),
          ...((discarding?.length ?? 0) > 8
            ? [t("git:discard.more", { count: (discarding?.length ?? 0) - 8 })]
            : []),
        ]}
        confirmLabel={t("git:discard.confirm")}
        onConfirm={async () => {
          if (discarding) await discard.mutateAsync(discarding);
        }}
      />
    </div>
  );
}

/** "*.log" for "logs/debug.log", null without extension. */
export function extensionPattern(path: string): string | null {
  const name = path.slice(path.lastIndexOf("/") + 1);
  const dot = name.lastIndexOf(".");
  return dot > 0 && dot < name.length - 1 ? `*${name.slice(dot)}` : null;
}

function rowId(item: ChangeItem): string {
  return `git-change-${item.key.replace(/[^a-zA-Z0-9_-]/g, "_")}`;
}
