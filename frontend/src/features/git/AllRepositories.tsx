import { useMutation } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { ArrowDown, ArrowUp, FolderGit2, RefreshCw } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { BranchCell, GitStateCell, NameCell, useCatalogue } from "@/features/projects";
import { ipc, type ProjectSummary } from "@/shared/lib/ipc";
import {
  Button,
  type Column,
  DataList,
  EmptyState,
  MultiSelect,
  RelativeTime,
  SearchInput,
  toast,
  useAppErrorHandler,
  ViewHeader,
} from "@/shared/ui";

/** Filters of the table. */
export type RepoFilter = "modified" | "unpushed" | "behind" | "conflicts" | "detached";

const FILTERS: readonly RepoFilter[] = ["modified", "unpushed", "behind", "conflicts", "detached"];

/** Rows of the table: repositories with a working tree, present on the disk. */
export function repositories(projects: readonly ProjectSummary[]): ProjectSummary[] {
  return projects.filter(
    (p) =>
      p.git !== null &&
      p.git.kind !== "bare" &&
      p.status !== "missing" &&
      p.status !== "volume_unavailable",
  );
}

/** Keeps the repositories matching every filter. */
export function filterRepositories(
  rows: readonly ProjectSummary[],
  filters: readonly RepoFilter[],
  text: string,
) {
  const needle = text.trim().toLowerCase();
  return rows.filter((p) => {
    const g = p.git;
    if (!g) return false;
    if (
      needle !== "" &&
      !p.title.toLowerCase().includes(needle) &&
      !p.path.toLowerCase().includes(needle)
    )
      return false;
    return filters.every((f) => {
      switch (f) {
        case "modified":
          return g.staged + g.unstaged + g.untracked > 0;
        case "unpushed":
          return g.ahead > 0 || (g.upstream === "" && !g.unborn && !g.detached);
        case "behind":
          return g.behind > 0;
        case "conflicts":
          return g.conflicts > 0;
        case "detached":
          return g.detached;
      }
    });
  });
}

/** The read is asked for the repositories shown first, at most this many. */
const VISIBLE_REQUEST = 200;

/** Projects › Git: every repository, its branch, changes and last commit. */
export function AllRepositories() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const onError = useAppErrorHandler();
  const { projects } = useCatalogue();
  const [filters, setFilters] = useState<RepoFilter[]>([]);
  const [text, setText] = useState("");
  const [selection, setSelection] = useState<Set<string>>(new Set());
  const all = useMemo(() => repositories(projects), [projects]);
  const rows = useMemo(() => filterRepositories(all, filters, text), [all, filters, text]);
  const shown = rows
    .slice(0, VISIBLE_REQUEST)
    .map((p) => p.id)
    .join(",");
  useEffect(() => {
    if (shown !== "") void ipc.git.requestStatuses(shown.split(",")).catch(() => undefined);
  }, [shown]);
  const fetchMany = useMutation({
    mutationFn: (ids: string[]) => ipc.git.fetchMany(ids),
    onSuccess: (_, ids) => toast.info(t("git:all.fetchStarted", { count: ids.length })),
    onError,
  });

  const columns: Column<ProjectSummary>[] = [
    {
      id: "name",
      header: t("git:all.columns.name"),
      width: 240,
      sortValue: (p) => p.title,
      cell: (p) => <NameCell project={p} />,
    },
    {
      id: "branch",
      header: t("git:all.columns.branch"),
      width: 160,
      sortValue: (p) => p.git?.branch ?? "",
      cell: (p) => <BranchCell project={p} />,
    },
    {
      id: "changes",
      header: t("git:all.columns.changes"),
      width: 120,
      sortValue: (p) => (p.git ? p.git.staged + p.git.unstaged + p.git.untracked : 0),
      cell: (p) => <GitStateCell project={p} />,
    },
    {
      id: "sync",
      header: t("git:all.columns.sync"),
      width: 100,
      sortValue: (p) => (p.git?.ahead ?? 0) + (p.git?.behind ?? 0),
      cell: (p) =>
        p.git?.hasAheadBehind ? (
          <span className="text-muted flex items-center gap-2 text-xs">
            <span
              className="flex items-center gap-0.5"
              title={t("git:header.aheadTitle", { count: p.git.ahead })}
            >
              <ArrowUp aria-hidden className="size-3" />
              {p.git.ahead}
            </span>
            <span
              className="flex items-center gap-0.5"
              title={t("git:header.behindTitle", { count: p.git.behind })}
            >
              <ArrowDown aria-hidden className="size-3" />
              {p.git.behind}
            </span>
          </span>
        ) : (
          <span className="text-faint text-xs">{t("git:all.noUpstream")}</span>
        ),
    },
    {
      id: "last",
      header: t("git:all.columns.lastCommit"),
      width: 280,
      sortValue: (p) => p.git?.lastCommitAt ?? 0,
      cell: (p) =>
        p.git && p.git.lastCommitAt > 0 ? (
          <span className="flex min-w-0 items-center gap-2 text-xs">
            <span className="truncate">{p.git.lastCommitSubject}</span>
            <span className="text-faint shrink-0">
              <RelativeTime date={p.git.lastCommitAt} />
            </span>
          </span>
        ) : null,
    },
  ];

  return (
    <div className="flex h-full min-h-0 flex-col">
      <ViewHeader
        icon={FolderGit2}
        title={t("git:all.title")}
        description={t("git:all.description", { count: all.length })}
      />
      <div className="flex flex-wrap items-center gap-2 px-4 py-2">
        <SearchInput
          value={text}
          onValueChange={setText}
          placeholder={t("git:all.search")}
          aria-label={t("git:all.search")}
          className="w-64"
        />
        <MultiSelect
          label={t("git:all.filters")}
          placeholder={t("git:all.filters")}
          values={filters}
          onValuesChange={setFilters}
          options={FILTERS.map((f) => ({ value: f, label: t(`git:all.filter.${f}`) }))}
        />
        <span className="flex-1" />
        <Button
          size="sm"
          icon={RefreshCw}
          disabled={selection.size === 0}
          loading={fetchMany.isPending}
          onClick={() => {
            fetchMany.mutate([...selection]);
          }}
        >
          {t("git:all.fetchSelection", { count: selection.size })}
        </Button>
      </div>
      <DataList
        rows={rows}
        columns={columns}
        getRowId={(p) => p.id}
        label={t("git:all.label")}
        selection={selection}
        onSelectionChange={setSelection}
        onActivate={(p) => {
          void navigate({ to: "/projects/$projectId/git", params: { projectId: p.id } });
        }}
        defaultSort={{ columnId: "last", direction: "desc" }}
        empty={
          <EmptyState
            icon={FolderGit2}
            title={all.length === 0 ? t("git:all.none") : t("git:all.noMatch")}
          />
        }
        className="min-h-0 flex-1"
      />
    </div>
  );
}
