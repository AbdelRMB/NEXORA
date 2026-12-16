import { useQuery } from "@tanstack/react-query";
import { FolderGit2, SearchX, TriangleAlert, X } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { AddFolderButton, RefreshButton, useDiscoveryStatus } from "@/features/discovery";
import { useFormat } from "@/shared/i18n/format";
import { AppError } from "@/shared/lib/errors";
import { ipc, type ProjectSummary } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  Button,
  type Column,
  DataList,
  DropdownMenu,
  EmptyState,
  ErrorState,
  Icon,
  Skeleton,
  techName,
  useErrorMessage,
  ViewHeader,
} from "@/shared/ui";

import { useProjectCommands } from "../actions/commands";
import { useProjectMenu } from "../actions/menu";
import { ProjectDialogs } from "../actions/ProjectDialogs";
import { activeFilters, filterProjects, groupOf, type Row, sortRows } from "../catalog";
import { useGitInfo, useProjectPages } from "../hooks";
import { useProjectList } from "../list-store";
import { shortPath } from "../path";
import {
  BranchCell,
  FavoriteToggle,
  GitHubCell,
  GitStateCell,
  LanguageCell,
  NameCell,
  TagsCell,
} from "./cells";
import { Highlight } from "./Highlight";
import { ProjectActions } from "./ProjectActions";
import { ProjectGrid } from "./ProjectGrid";
import { Toolbar } from "./Toolbar";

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

/** The whole catalogue, every status: the list filters it in the page. */
function useCatalogue() {
  const pages = useProjectPages({ allStatuses: true });
  const { hasNextPage, isFetchingNextPage, fetchNextPage } = pages;
  useEffect(() => {
    if (hasNextPage && !isFetchingNextPage) void fetchNextPage();
  }, [hasNextPage, isFetchingNextPage, fetchNextPage]);
  const projects = useMemo(() => pages.data?.pages.flatMap((p) => p.items) ?? [], [pages.data]);
  return { pages, projects };
}

/** Actions on the selected projects. */
function SelectionBar({ selected, onClear }: { selected: ProjectSummary[]; onClear: () => void }) {
  const { t } = useTranslation();
  const menu = useProjectMenu();
  return (
    <div
      role="toolbar"
      aria-label={t("projects:bulk.label")}
      className="border-border bg-accent-subtle mx-4 mb-2 flex items-center gap-2 rounded-md border px-3 py-1.5 text-sm"
    >
      <span className="font-medium">{t("projects:bulk.selected", { count: selected.length })}</span>
      <DropdownMenu
        trigger={
          <Button size="xs" variant="secondary">
            {t("projects:bulk.actions")}
          </Button>
        }
        items={menu(selected)}
      />
      <span className="flex-1" />
      <Button size="xs" variant="ghost" icon={X} onClick={onClear}>
        {t("projects:bulk.clear")}
      </Button>
    </div>
  );
}

/**
 * The GitHub repositories found on this computer (searched at each launch
 * and on demand) and the folders added by hand: search, filters, sorts,
 * groups, list or cards, actions on one or several projects.
 */
export function ProjectsView() {
  const { t } = useTranslation();
  const format = useFormat();
  const commands = useProjectCommands();
  const menu = useProjectMenu();
  const { data: status } = useDiscoveryStatus();
  const { pages, projects } = useCatalogue();
  const criteria = useProjectList((s) => s.criteria);
  const sort = useProjectList((s) => s.sort);
  const group = useProjectList((s) => s.group);
  const layout = useProjectList((s) => s.layout);
  const clearFilters = useProjectList((s) => s.clearFilters);
  const setCriteria = useProjectList((s) => s.setCriteria);
  const volumes = useQuery({
    queryKey: queryKeys.discovery.volumes(),
    queryFn: ipc.discovery.volumes,
  });
  const [selection, setSelection] = useState<Set<string>>(new Set());
  // "Recently opened" is measured from the time the view was shown.
  const [now] = useState(() => Date.now());

  const rows = useMemo(() => {
    const filtered = filterProjects(projects, criteria, now);
    return sortRows(filtered, sort, criteria.text.trim() !== "");
  }, [projects, criteria, sort, now]);
  const byId = useMemo(() => new Map(rows.map((r) => [r.project.id, r])), [rows]);
  const selected = rows.filter((r) => selection.has(r.project.id)).map((r) => r.project);

  const open = commands.open;
  /** Shortcuts of the active project: F, Ctrl+Enter, Ctrl+`. */
  const onKey = (p: ProjectSummary, event: React.KeyboardEvent): boolean => {
    const mod = event.ctrlKey || event.metaKey;
    if (!mod && !event.altKey && event.key.toLowerCase() === "f") {
      commands.favorite([p], !p.favorite);
      return true;
    }
    if (mod && event.key === "Enter") {
      commands.openIn([p], "editor");
      return true;
    }
    if (mod && (event.key === "`" || event.code === "Backquote")) {
      commands.terminal(p);
      return true;
    }
    return false;
  };
  const groupLabel = (key: string, count: number) => {
    let label = key;
    if (key === "~none") label = t("projects:group.none_value");
    else if (key.startsWith("~status:")) label = t(`projects:status.${key.slice(8)}`);
    else if (group === "language") label = techName(key);
    else if (group === "volume") {
      const v = volumes.data?.find((x) => x.id === key);
      label = v ? (v.label ? `${v.root} ${v.label}` : v.root) : key;
    }
    return t("projects:group.header", { name: label, count });
  };
  const rowOf = (p: ProjectSummary): Row =>
    byId.get(p.id) ?? { project: p, match: { score: 0, title: [], path: [] } };

  const columns: Column<ProjectSummary>[] = [
    {
      id: "favorite",
      header: t("projects:columns.favorite"),
      hideHeader: true,
      width: 36,
      minWidth: 36,
      cell: (p) => <FavoriteToggle project={p} />,
    },
    {
      id: "name",
      header: t("projects:columns.name"),
      width: 240,
      cell: (p) => <NameCell project={p} highlight={rowOf(p).match.title} />,
    },
    {
      id: "path",
      header: t("projects:columns.path"),
      width: 220,
      cell: (p) => {
        const indices = rowOf(p).match.path;
        return (
          <span className="text-faint truncate font-mono text-xs" title={p.path}>
            {indices.length > 0 ? <Highlight text={p.path} indices={indices} /> : shortPath(p.path)}
          </span>
        );
      },
    },
    {
      id: "language",
      header: t("projects:columns.language"),
      width: 120,
      cell: (p) => <LanguageCell language={p.language} />,
    },
    {
      id: "branch",
      header: t("projects:columns.branch"),
      width: 140,
      cell: (p) => <BranchCell project={p} />,
    },
    {
      id: "git",
      header: t("projects:columns.git"),
      width: 130,
      cell: (p) => <GitStateCell project={p} />,
    },
    {
      id: "github",
      header: t("projects:columns.github"),
      width: 180,
      cell: (p) => <GitHubCell project={p} />,
    },
    {
      id: "tags",
      header: t("projects:columns.tags"),
      width: 140,
      cell: (p) => <TagsCell project={p} />,
    },
    {
      id: "opened",
      header: t("projects:columns.opened"),
      width: 110,
      cell: (p) =>
        p.lastOpenedAt > 0 ? (
          <span className="text-muted text-xs">{format.relative(p.lastOpenedAt)}</span>
        ) : null,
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

  const filtering = criteria.text.trim() !== "" || activeFilters(criteria) > 0;
  const empty = filtering ? (
    <EmptyState
      icon={SearchX}
      title={t("projects:noResult")}
      description={t("projects:noResultDescription")}
      action={
        <Button
          size="xs"
          variant="secondary"
          onClick={() => {
            clearFilters();
            setCriteria({ text: "" });
          }}
        >
          {t("projects:filters.clear")}
        </Button>
      }
    />
  ) : (
    <EmptyState
      icon={FolderGit2}
      title={
        criteria.view !== "default"
          ? t(`projects:emptyView.${criteria.view}`)
          : status?.running
            ? t("projects:emptyScanning")
            : t("projects:empty")
      }
      {...(criteria.view === "default" ? { description: t("projects:emptyDescription") } : {})}
    />
  );

  return (
    <div className="flex h-full flex-col">
      <ViewHeader
        icon={FolderGit2}
        title={t("shell:nav.projects")}
        description={t("projects:description")}
        actions={
          <div className="flex items-center gap-2">
            {status?.running && (
              <span className="text-muted text-xs" role="status">
                {t("projects:scanning", { folders: status.progress?.totals.visited ?? 0 })}
              </span>
            )}
            <RefreshButton />
            <AddFolderButton />
          </div>
        }
      />
      <Toolbar projects={projects} total={rows.length} />
      <GitUnavailable />
      {selected.length > 1 && (
        <SelectionBar
          selected={selected}
          onClear={() => {
            setSelection(new Set());
          }}
        />
      )}
      {pages.isError ? (
        <ErrorState error={pages.error} onRetry={() => void pages.refetch()} />
      ) : pages.isPending ? (
        <div className="flex flex-col gap-2 px-4">
          <Skeleton className="h-6" />
          <Skeleton className="h-6" />
        </div>
      ) : layout === "grid" ? (
        rows.length === 0 ? (
          empty
        ) : (
          <ProjectGrid
            rows={rows}
            selection={selection}
            onSelectionChange={setSelection}
            onOpen={open}
            onKey={onKey}
          />
        )
      ) : (
        <DataList
          className="flex-1"
          label={t("projects:label")}
          rows={rows.map((r) => r.project)}
          columns={columns}
          getRowId={(p) => p.id}
          selection={selection}
          onSelectionChange={setSelection}
          onActivate={open}
          onRowKeyDown={onKey}
          rowMenu={(p) => menu(selection.has(p.id) && selection.size > 1 ? selected : [p])}
          {...(group !== "none"
            ? { groupBy: (p: ProjectSummary) => groupOf(p, group), renderGroup: groupLabel }
            : {})}
          empty={empty}
        />
      )}
      <ProjectDialogs />
    </div>
  );
}
