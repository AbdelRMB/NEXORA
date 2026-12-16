import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { EyeOff, FolderGit2, FolderSearch, MoreHorizontal, Trash2 } from "lucide-react";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { useFormat } from "@/shared/i18n/format";
import { type DiscoveredProject, ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  Badge,
  type Column,
  ConfirmDialog,
  DataList,
  DropdownMenu,
  EmptyState,
  ErrorState,
  IconButton,
  SegmentedControl,
  Skeleton,
  toast,
  useAppErrorHandler,
  ViewHeader,
} from "@/shared/ui";

import { useDiscoveryStatus } from "./hooks";
import { AddFolderButton, RefreshButton } from "./scan";

type Filter = "all" | "missing";
type Pending = "delete" | "ignore" | null;

function ProjectActions({ project }: { project: DiscoveredProject }) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const onError = useAppErrorHandler();
  const [pending, setPending] = useState<Pending>(null);
  const refresh = () => queryClient.invalidateQueries({ queryKey: queryKeys.discovery.projects() });
  const remove = useMutation({
    mutationFn: () => ipc.discovery.deleteFromDisk(project.id),
    onError,
    onSuccess: () => {
      toast.success(t("projects:delete.done", { name: project.name }));
    },
    onSettled: refresh,
  });
  const ignore = useMutation({
    mutationFn: () => ipc.discovery.ignoreProject(project.id),
    onError,
    onSuccess: () => {
      toast.success(t("projects:ignore.done", { name: project.name }));
    },
    onSettled: refresh,
  });
  const exclude = useMutation({
    mutationFn: () => ipc.discovery.excludePath(project.path),
    onError,
    onSuccess: () => {
      toast.success(t("projects:exclude.done"));
    },
  });
  const missing = project.status !== "active";
  return (
    <>
      <DropdownMenu
        align="end"
        trigger={
          <IconButton
            icon={MoreHorizontal}
            size="xs"
            label={t("projects:actions", { name: project.name })}
          />
        }
        items={[
          {
            kind: "item",
            id: "exclude",
            icon: FolderSearch,
            label: t("projects:exclude.action"),
            onSelect: () => {
              exclude.mutate();
            },
          },
          {
            kind: "item",
            id: "ignore",
            icon: EyeOff,
            label: t("projects:ignore.action"),
            onSelect: () => {
              setPending("ignore");
            },
          },
          { kind: "separator", id: "sep" },
          {
            kind: "item",
            id: "delete",
            icon: Trash2,
            danger: true,
            disabled: missing,
            label: t("projects:delete.action"),
            onSelect: () => {
              setPending("delete");
            },
          },
        ]}
      />
      <ConfirmDialog
        open={pending === "delete"}
        onOpenChange={(open) => {
          if (!open) setPending(null);
        }}
        title={t("projects:delete.title", { name: project.name })}
        description={project.path}
        consequences={[
          t("projects:delete.recycleBin"),
          t("projects:delete.localWork"),
          t("projects:delete.github"),
        ]}
        confirmationText={project.name}
        confirmLabel={t("projects:delete.confirm")}
        onConfirm={() => remove.mutateAsync()}
      />
      <ConfirmDialog
        open={pending === "ignore"}
        onOpenChange={(open) => {
          if (!open) setPending(null);
        }}
        title={t("projects:ignore.title", { name: project.name })}
        description={t("projects:ignore.description")}
        consequences={[t("projects:ignore.consequence")]}
        confirmLabel={t("projects:ignore.action")}
        onConfirm={() => ignore.mutateAsync()}
      />
    </>
  );
}

/**
 * The GitHub repositories found on this computer (searched at each launch
 * and on demand) and the folders added by hand.
 */
export function ProjectsView() {
  const { t } = useTranslation();
  const format = useFormat();
  const [filter, setFilter] = useState<Filter>("all");
  const { data: status } = useDiscoveryStatus();
  const projects = useQuery({
    queryKey: queryKeys.discovery.projects(),
    queryFn: ipc.discovery.projects,
  });
  const rows = useMemo(
    () => (projects.data ?? []).filter((p) => filter === "all" || p.status !== "active"),
    [projects.data, filter],
  );
  const columns: Column<DiscoveredProject>[] = [
    {
      id: "name",
      header: t("projects:columns.name"),
      width: 200,
      sortValue: (p) => p.name,
      cell: (p) => (
        <span className="flex min-w-0 items-center gap-1.5">
          <span className="truncate">{p.name}</span>
          {p.status !== "active" && (
            <Badge tone="warning">{t(`projects:status.${p.status}`)}</Badge>
          )}
        </span>
      ),
    },
    {
      id: "repository",
      header: t("projects:columns.repository"),
      width: 220,
      sortValue: (p) => (p.github ? `${p.owner}/${p.repo}` : ""),
      cell: (p) => (
        <span className="flex min-w-0 items-center gap-1.5">
          <span className="truncate">
            {p.github ? `${p.owner}/${p.repo}` : t("projects:notOnGitHub")}
          </span>
          {p.source === "manual" && <Badge>{t("projects:manual")}</Badge>}
          {p.clones > 1 && <Badge>{t("projects:clones", { count: p.clones })}</Badge>}
        </span>
      ),
    },
    {
      id: "branch",
      header: t("projects:columns.branch"),
      width: 120,
      sortValue: (p) => p.branch,
      cell: (p) => <span className="truncate font-mono text-xs">{p.branch}</span>,
    },
    {
      id: "technologies",
      header: t("projects:columns.technologies"),
      width: 160,
      cell: (p) => <span className="text-muted truncate">{(p.technologies ?? []).join(", ")}</span>,
    },
    {
      id: "path",
      header: t("projects:columns.path"),
      width: 320,
      sortValue: (p) => p.path,
      cell: (p) => (
        <span className="text-faint truncate font-mono text-xs" title={p.path}>
          {p.path}
        </span>
      ),
    },
    {
      id: "found",
      header: t("projects:columns.found"),
      width: 110,
      align: "end",
      sortValue: (p) => p.foundAt,
      cell: (p) => <span className="text-faint">{format.relative(p.foundAt)}</span>,
    },
    {
      id: "actions",
      header: t("projects:columns.actions"),
      width: 72,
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
          options={(["all", "missing"] as const).map((value) => ({
            value,
            label: t(`projects:filters.${value}`),
          }))}
        />
        <span className="text-faint text-xs tabular-nums">
          {t("projects:count", { count: rows.length })}
        </span>
        <span className="flex-1" />
        {status?.running && (
          <span className="text-muted text-xs" role="status">
            {t("projects:scanning", { folders: status.progress?.totals.visited ?? 0 })}
          </span>
        )}
      </div>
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
          defaultSort={{ columnId: "name", direction: "asc" }}
          empty={
            <EmptyState
              icon={FolderGit2}
              title={status?.running ? t("projects:emptyScanning") : t("projects:empty")}
              description={t("projects:emptyDescription")}
            />
          }
        />
      )}
    </div>
  );
}
