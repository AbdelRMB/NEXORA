import { useNavigate } from "@tanstack/react-router";
import { FolderGit2, TriangleAlert } from "lucide-react";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { AddFolderButton, RefreshButton, useDiscoveryStatus } from "@/features/discovery";
import { useFormat } from "@/shared/i18n/format";
import { AppError } from "@/shared/lib/errors";
import type { ProjectQuery, ProjectSummary } from "@/shared/lib/ipc";
import {
  Button,
  type Column,
  DataList,
  EmptyState,
  ErrorState,
  Icon,
  SegmentedControl,
  Skeleton,
  useErrorMessage,
  ViewHeader,
} from "@/shared/ui";

import { useGitInfo, useProjectPages } from "../hooks";
import {
  BranchCell,
  FavoriteToggle,
  GitHubCell,
  GitStateCell,
  LanguageCell,
  NameCell,
  PathCell,
  TagsCell,
} from "./cells";
import { ProjectActions } from "./ProjectActions";

type Filter = "all" | "favorites" | "missing";

const QUERIES: Record<Filter, ProjectQuery> = {
  all: {},
  favorites: { favoritesOnly: true },
  missing: { statuses: ["missing", "volume_unavailable"] },
};

/** Tells why Git states are missing when git cannot be used. */
function GitUnavailable() {
  const { data: info } = useGitInfo();
  const errorMessage = useErrorMessage();
  if (!info || info.available) return null;
  const message = errorMessage(
    new AppError(info.errorCode, { version: info.version, minimum: info.minimum }),
  );
  return (
    <div
      role="status"
      className="border-warning/40 bg-warning/10 text-fg mx-4 mb-2 flex items-center gap-2 rounded-md border px-3 py-2 text-sm"
    >
      <Icon icon={TriangleAlert} size="sm" className="text-warning" />
      <span>{message}</span>
    </div>
  );
}

/**
 * The GitHub repositories found on this computer (searched at each launch
 * and on demand) and the folders added by hand, with their Git state.
 */
export function ProjectsView() {
  const { t } = useTranslation();
  const format = useFormat();
  const navigate = useNavigate();
  const [filter, setFilter] = useState<Filter>("all");
  const { data: status } = useDiscoveryStatus();
  const projects = useProjectPages(QUERIES[filter]);
  const rows = useMemo(
    () => projects.data?.pages.flatMap((page) => page.items) ?? [],
    [projects.data],
  );
  const total = projects.data?.pages[0]?.total ?? 0;

  const columns: Column<ProjectSummary>[] = [
    {
      id: "favorite",
      header: t("projects:columns.favorite"),
      hideHeader: true,
      width: 36,
      minWidth: 36,
      sortValue: (p) => (p.favorite ? 0 : 1),
      cell: (p) => <FavoriteToggle project={p} />,
    },
    {
      id: "name",
      header: t("projects:columns.name"),
      width: 200,
      sortValue: (p) => p.title,
      cell: (p) => <NameCell project={p} />,
    },
    {
      id: "path",
      header: t("projects:columns.path"),
      width: 200,
      sortValue: (p) => p.path,
      cell: (p) => <PathCell path={p.path} />,
    },
    {
      id: "language",
      header: t("projects:columns.language"),
      width: 120,
      sortValue: (p) => p.language,
      cell: (p) => <LanguageCell language={p.language} />,
    },
    {
      id: "branch",
      header: t("projects:columns.branch"),
      width: 120,
      sortValue: (p) => p.git?.branch ?? "",
      cell: (p) => <BranchCell project={p} />,
    },
    {
      id: "git",
      header: t("projects:columns.git"),
      width: 130,
      sortValue: (p) =>
        p.git ? p.git.conflicts * 1000 + p.git.staged + p.git.unstaged + p.git.untracked : -1,
      cell: (p) => <GitStateCell project={p} />,
    },
    {
      id: "github",
      header: t("projects:columns.github"),
      width: 200,
      sortValue: (p) => (p.remote?.github ? `${p.remote.owner}/${p.remote.repo}` : ""),
      cell: (p) => <GitHubCell project={p} />,
    },
    {
      id: "tags",
      header: t("projects:columns.tags"),
      width: 110,
      cell: (p) => <TagsCell project={p} />,
    },
    {
      id: "opened",
      header: t("projects:columns.opened"),
      width: 110,
      align: "end",
      sortValue: (p) => p.lastOpenedAt,
      cell: (p) => (
        <span className="text-faint">
          {p.lastOpenedAt > 0 ? format.relative(p.lastOpenedAt) : t("projects:neverOpened")}
        </span>
      ),
    },
    {
      id: "actions",
      header: t("projects:columns.actions"),
      hideHeader: true,
      width: 56,
      align: "end",
      cell: (p) => <ProjectActions project={p} />,
    },
  ];

  return (
    <div className="flex h-full flex-col">
      <ViewHeader
        icon={FolderGit2}
        title={t("shell:nav.projects")}
        description={t("projects:description")}
        actions={
          <div className="flex items-center gap-2">
            <RefreshButton />
            <AddFolderButton />
          </div>
        }
      />
      <div className="flex items-center gap-2 px-4 py-2">
        <SegmentedControl
          size="xs"
          label={t("projects:filters.label")}
          value={filter}
          onValueChange={setFilter}
          options={(["all", "favorites", "missing"] as const).map((value) => ({
            value,
            label: t(`projects:filters.${value}`),
          }))}
        />
        <span className="text-faint text-xs tabular-nums">
          {t("projects:count", { count: total })}
        </span>
        <span className="flex-1" />
        {status?.running && (
          <span className="text-muted text-xs" role="status">
            {t("projects:scanning", { folders: status.progress?.totals.visited ?? 0 })}
          </span>
        )}
      </div>
      <GitUnavailable />
      {projects.isError ? (
        <ErrorState error={projects.error} onRetry={() => void projects.refetch()} />
      ) : projects.isPending ? (
        <div className="flex flex-col gap-2 px-4">
          <Skeleton className="h-6" />
          <Skeleton className="h-6" />
        </div>
      ) : (
        <DataList
          className="flex-1"
          label={t("projects:label")}
          rows={rows}
          columns={columns}
          getRowId={(p) => p.id}
          onActivate={(p) => {
            void navigate({ to: "/projects/$projectId", params: { projectId: p.id } });
          }}
          empty={
            <EmptyState
              icon={FolderGit2}
              title={status?.running ? t("projects:emptyScanning") : t("projects:empty")}
              description={t("projects:emptyDescription")}
            />
          }
        />
      )}
      {projects.hasNextPage && (
        <div className="border-border flex items-center justify-center gap-3 border-t px-4 py-2 text-xs">
          <span className="text-faint">
            {t("projects:more.shown", { shown: rows.length, total })}
          </span>
          <Button
            size="xs"
            variant="secondary"
            loading={projects.isFetchingNextPage}
            onClick={() => void projects.fetchNextPage()}
          >
            {t("projects:more.load")}
          </Button>
        </div>
      )}
    </div>
  );
}
