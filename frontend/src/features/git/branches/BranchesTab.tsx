import {
  Cloud,
  GitBranch,
  GitCompare,
  GitMerge,
  MoreHorizontal,
  Pencil,
  Plus,
  Trash2,
} from "lucide-react";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import type { GitBranch as Branch } from "@/shared/lib/ipc";
import {
  Badge,
  Button,
  ContextMenu,
  DropdownMenu,
  EmptyState,
  ErrorState,
  IconButton,
  type MenuEntry,
  RelativeTime,
  SearchInput,
  Skeleton,
} from "@/shared/ui";

import { useGitBranches } from "../hooks";
import { useBranchActions } from "./useBranchActions";

const RECENT = 5;

/** Local, remote and recent branches with their actions. */
export function BranchesTab({ projectId }: { projectId: string }) {
  const { t } = useTranslation();
  const [search, setSearch] = useState("");
  const branches = useGitBranches(projectId);
  const list = useMemo(() => branches.data ?? [], [branches.data]);
  const actions = useBranchActions(projectId, list);
  const filtered = list.filter((b) => b.name.toLowerCase().includes(search.trim().toLowerCase()));
  const locals = filtered.filter((b) => !b.remote);
  const remotes = filtered.filter((b) => b.remote);
  const recent = [...locals].sort((a, b) => b.date - a.date).slice(0, RECENT);

  const menu = (b: Branch): MenuEntry[] => [
    {
      kind: "item",
      id: "checkout",
      icon: GitBranch,
      label: t("git:branches.checkout"),
      disabled: b.current,
      onSelect: () => {
        actions.checkout(b);
      },
    },
    {
      kind: "item",
      id: "new",
      icon: Plus,
      label: t("git:branches.newFrom", { branch: b.name }),
      onSelect: () => {
        actions.newBranch(b.name);
      },
    },
    ...(b.remote
      ? []
      : [
          {
            kind: "item" as const,
            id: "rename",
            icon: Pencil,
            label: t("git:branches.renameAction"),
            onSelect: () => {
              actions.rename(b);
            },
          },
        ]),
    ...(b.current
      ? []
      : [
          { kind: "separator" as const, id: "sep-merge" },
          {
            kind: "item" as const,
            id: "merge",
            icon: GitMerge,
            label: t("git:branches.mergeInto", { branch: b.name, current: actions.current }),
            onSelect: () => {
              actions.merge(b.name, false);
            },
          },
          {
            kind: "item" as const,
            id: "squash",
            label: t("git:branches.squashInto", { branch: b.name, current: actions.current }),
            onSelect: () => {
              actions.merge(b.name, true);
            },
          },
          {
            kind: "item" as const,
            id: "rebase",
            label: t("git:branches.rebaseOnto", { branch: b.name, current: actions.current }),
            onSelect: () => {
              actions.rebase(b.name);
            },
          },
          {
            kind: "item" as const,
            id: "compare",
            icon: GitCompare,
            label: t("git:branches.compareWith", { branch: b.name }),
            onSelect: () => {
              actions.compare(b.name);
            },
          },
        ]),
    { kind: "separator", id: "sep" },
    {
      kind: "item",
      id: "delete",
      icon: Trash2,
      danger: true,
      disabled: b.current,
      label: b.remote ? t("git:branches.deleteRemoteAction") : t("git:branches.deleteAction"),
      onSelect: () => {
        actions.remove(b);
      },
    },
  ];

  const row = (b: Branch) => (
    <ContextMenu key={(b.remote ? "r:" : "l:") + b.name} items={menu(b)}>
      <li
        className="hover:bg-surface-hover group flex items-center gap-2 px-3 py-1.5"
        onDoubleClick={() => {
          if (!b.current) actions.checkout(b);
        }}
      >
        {b.remote ? (
          <Cloud aria-hidden className="text-muted size-4 shrink-0" />
        ) : (
          <GitBranch aria-hidden className="text-muted size-4 shrink-0" />
        )}
        <div className="flex min-w-0 flex-1 flex-col">
          <span className="flex items-center gap-2 text-sm">
            <span className="truncate font-medium" data-selectable>
              {b.name}
            </span>
            {b.current && <Badge tone="info">{t("git:branches.current")}</Badge>}
            {b.upstreamGone && <Badge tone="warning">{t("git:branches.gone")}</Badge>}
            {b.hasAheadBehind && (b.ahead > 0 || b.behind > 0) && (
              <span className="text-muted text-xs">
                {t("git:branches.aheadBehind", { ahead: b.ahead, behind: b.behind })}
              </span>
            )}
          </span>
          <span className="text-faint truncate text-xs">
            {b.subject} · {b.author} · <RelativeTime date={b.date} />
          </span>
        </div>
        {!b.current && (
          <Button
            size="xs"
            variant="ghost"
            className="opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
            onClick={() => {
              actions.checkout(b);
            }}
          >
            {t("git:branches.checkout")}
          </Button>
        )}
        <DropdownMenu
          align="end"
          trigger={
            <IconButton
              size="xs"
              icon={MoreHorizontal}
              label={t("git:branches.actions", { branch: b.name })}
            />
          }
          items={menu(b)}
        />
      </li>
    </ContextMenu>
  );

  const section = (title: string, rows: Branch[]) =>
    rows.length > 0 && (
      <section aria-label={title}>
        <h3 className="text-muted px-3 pt-3 pb-1 text-xs font-semibold">
          {title} <span className="text-faint font-normal">{rows.length}</span>
        </h3>
        <ul>{rows.map(row)}</ul>
      </section>
    );

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex items-center gap-2 p-2">
        <SearchInput
          value={search}
          onValueChange={setSearch}
          placeholder={t("git:branches.search")}
          aria-label={t("git:branches.search")}
          className="flex-1"
        />
        <Button
          size="sm"
          icon={Plus}
          onClick={() => {
            actions.newBranch();
          }}
        >
          {t("git:branches.new")}
        </Button>
      </div>
      <div className="min-h-0 flex-1 overflow-auto pb-3">
        {branches.isPending ? (
          <Skeleton className="m-3 h-8" />
        ) : branches.isError ? (
          <ErrorState error={branches.error} onRetry={() => void branches.refetch()} />
        ) : filtered.length === 0 ? (
          <EmptyState icon={GitBranch} title={t("git:branches.none")} />
        ) : (
          <>
            {search === "" && section(t("git:branches.recent"), recent)}
            {section(t("git:branches.local"), locals)}
            {section(t("git:branches.remote"), remotes)}
          </>
        )}
      </div>
      {actions.dialogs}
    </div>
  );
}
