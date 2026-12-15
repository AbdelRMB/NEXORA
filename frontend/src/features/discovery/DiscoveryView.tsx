import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FolderSearch, MoreHorizontal, Pause, Play, Radar, Trash2, X } from "lucide-react";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { useFormat } from "@/shared/i18n/format";
import {
  type DiscoveredProject,
  type DiscoveryProgress,
  type DiscoveryRun,
  type DiscoveryVolume,
  ipc,
} from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  Badge,
  Button,
  type Column,
  ConfirmDialog,
  DataList,
  DropdownMenu,
  EmptyState,
  ErrorState,
  IconButton,
  ProgressBar,
  SegmentedControl,
  Skeleton,
  Switch,
  Tabs,
  TabsContent,
  toast,
  useAppErrorHandler,
  ViewHeader,
} from "@/shared/ui";

import { useDiscoveryStatus, useScanControl, useScanPaused } from "./hooks";

type Section = "projects" | "volumes" | "history";
type Filter = "all" | "github" | "git" | "nogit" | "missing";

function matches(project: DiscoveredProject, filter: Filter): boolean {
  switch (filter) {
    case "github":
      return project.github;
    case "git":
      return project.kind !== "project" && !project.github;
    case "nogit":
      return project.kind === "project";
    case "missing":
      return project.status !== "active";
    default:
      return true;
  }
}

/** Scan actions shown in the header. */
function ScanActions() {
  const { t } = useTranslation();
  const { data: status } = useDiscoveryStatus();
  const paused = useScanPaused(status);
  const control = useScanControl();
  if (!status?.running) {
    return (
      <Button
        icon={Radar}
        variant="primary"
        size="sm"
        loading={control.isPending}
        onClick={() => {
          control.mutate("start");
        }}
      >
        {t("discovery:actions.start")}
      </Button>
    );
  }
  return (
    <div className="flex items-center gap-1">
      <IconButton
        icon={paused ? Play : Pause}
        label={paused ? t("discovery:actions.resume") : t("discovery:actions.pause")}
        disabled={control.isPending}
        onClick={() => {
          control.mutate(paused ? "resume" : "pause");
        }}
      />
      <IconButton
        icon={X}
        label={t("discovery:actions.cancel")}
        disabled={control.isPending}
        onClick={() => {
          control.mutate("cancel");
        }}
      />
    </div>
  );
}

/** Live progress of the running scan, one line per folder walked. */
function ScanProgress({ progress, paused }: { progress: DiscoveryProgress; paused: boolean }) {
  const { t } = useTranslation();
  const format = useFormat();
  const { totals } = progress;
  return (
    <section
      aria-label={t("discovery:progress.title")}
      className="border-border flex flex-col gap-2 border-b px-4 py-3"
    >
      <div className="flex items-center gap-2 text-sm">
        <span className="font-medium">
          {paused ? t("discovery:progress.paused") : t("discovery:progress.title")}
        </span>
        <span className="text-faint text-xs">
          {t("discovery:progress.elapsed", { duration: format.duration(progress.elapsedMs) })}
        </span>
      </div>
      <p className="text-muted text-xs">
        {t("discovery:progress.summary", {
          folders: totals.visited,
          repos: totals.repos,
          github: totals.github,
          projects: totals.projects,
        })}
      </p>
      <ul className="flex flex-col gap-1.5">
        {(progress.roots ?? []).map((root) => (
          <li key={root.path} className="flex flex-col gap-1">
            <div className="flex items-center gap-2 text-xs">
              <span className="text-fg min-w-0 truncate font-mono">{root.path}</span>
              <span className="text-faint shrink-0">
                {t(`discovery:progress.states.${root.state}`)}
              </span>
              <span className="flex-1" />
              <span className="text-faint shrink-0 tabular-nums">
                {t("discovery:progress.rootSummary", {
                  folders: root.totals.visited,
                  rate: format.number(Math.round(root.perSecond)),
                })}
              </span>
            </div>
            {root.state === "running" && (
              <>
                <ProgressBar value={null} label={t("discovery:progress.title")} />
                <span className="text-faint truncate font-mono text-2xs" title={root.current}>
                  {root.current}
                </span>
              </>
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}

function providerLabel(project: DiscoveredProject, t: (key: string) => string): string {
  if (project.kind === "project") return t("discovery:projects.providers.noGit");
  if (!project.provider) return t("discovery:projects.providers.none");
  return t(`discovery:projects.providers.${project.provider}`);
}

function ProjectActions({ project }: { project: DiscoveredProject }) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const onError = useAppErrorHandler();
  const [confirm, setConfirm] = useState(false);
  const ignore = useMutation({
    mutationFn: () => ipc.discovery.ignoreProject(project.id),
    onError,
    onSuccess: () => {
      toast.success(t("discovery:projects.removed", { name: project.name }));
    },
    onSettled: () => queryClient.invalidateQueries({ queryKey: queryKeys.discovery.projects() }),
  });
  const exclude = useMutation({
    mutationFn: () => ipc.discovery.excludePath(project.path),
    onError,
    onSuccess: () => {
      toast.success(t("discovery:projects.excluded"));
    },
  });
  return (
    <>
      <DropdownMenu
        align="end"
        trigger={
          <IconButton
            icon={MoreHorizontal}
            size="xs"
            label={t("discovery:projects.actions", { name: project.name })}
          />
        }
        items={[
          {
            kind: "item",
            id: "exclude",
            icon: FolderSearch,
            label: t("discovery:projects.exclude"),
            onSelect: () => {
              exclude.mutate();
            },
          },
          {
            kind: "item",
            id: "ignore",
            icon: Trash2,
            danger: true,
            label: t("discovery:projects.ignore"),
            onSelect: () => {
              setConfirm(true);
            },
          },
        ]}
      />
      <ConfirmDialog
        open={confirm}
        onOpenChange={setConfirm}
        title={t("discovery:projects.ignoreTitle", { name: project.name })}
        description={t("discovery:projects.ignoreDescription")}
        consequences={[
          t("discovery:projects.ignoreConsequenceList"),
          t("discovery:projects.ignoreConsequenceScan"),
        ]}
        confirmLabel={t("discovery:projects.ignore")}
        onConfirm={() => ignore.mutateAsync()}
      />
    </>
  );
}

function ProjectsSection() {
  const { t } = useTranslation();
  const format = useFormat();
  const [filter, setFilter] = useState<Filter>("all");
  const projects = useQuery({
    queryKey: queryKeys.discovery.projects(),
    queryFn: ipc.discovery.projects,
  });
  const rows = useMemo(
    () => (projects.data ?? []).filter((p) => matches(p, filter)),
    [projects.data, filter],
  );
  const columns: Column<DiscoveredProject>[] = [
    {
      id: "name",
      header: t("discovery:projects.columns.name"),
      width: 200,
      sortValue: (p) => p.name,
      cell: (p) => (
        <span className="flex min-w-0 items-center gap-1.5">
          <span className="truncate">{p.name}</span>
          {p.status !== "active" && (
            <Badge tone="warning">{t(`discovery:projects.status.${p.status}`)}</Badge>
          )}
        </span>
      ),
    },
    {
      id: "remote",
      header: t("discovery:projects.columns.remote"),
      width: 200,
      sortValue: (p) => providerLabel(p, t),
      cell: (p) => (
        <span className="flex min-w-0 items-center gap-1.5">
          <span className="truncate">
            {p.owner && p.repo ? `${p.owner}/${p.repo}` : providerLabel(p, t)}
          </span>
          {p.github && <Badge tone="accent">{t("discovery:projects.providers.github")}</Badge>}
          {p.clones > 1 && <Badge>{t("discovery:projects.clones", { count: p.clones })}</Badge>}
        </span>
      ),
    },
    {
      id: "branch",
      header: t("discovery:projects.columns.branch"),
      width: 120,
      sortValue: (p) => p.branch,
      cell: (p) => <span className="truncate font-mono text-xs">{p.branch}</span>,
    },
    {
      id: "technologies",
      header: t("discovery:projects.columns.technologies"),
      width: 160,
      cell: (p) => <span className="text-muted truncate">{(p.technologies ?? []).join(", ")}</span>,
    },
    {
      id: "path",
      header: t("discovery:projects.columns.path"),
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
      header: t("discovery:projects.columns.found"),
      width: 110,
      align: "end",
      sortValue: (p) => p.foundAt,
      cell: (p) => <span className="text-faint">{format.relative(p.foundAt)}</span>,
    },
    {
      id: "actions",
      header: t("discovery:projects.columns.actions"),
      width: 72,
      align: "end",
      cell: (p) => <ProjectActions project={p} />,
    },
  ];
  if (projects.isError) {
    return <ErrorState error={projects.error} onRetry={() => void projects.refetch()} />;
  }
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex items-center gap-2 px-4 py-2">
        <SegmentedControl
          size="xs"
          label={t("discovery:projects.filters.label")}
          value={filter}
          onValueChange={setFilter}
          options={(["all", "github", "git", "nogit", "missing"] as const).map((value) => ({
            value,
            label: t(`discovery:projects.filters.${value}`),
          }))}
        />
        <span className="text-faint text-xs tabular-nums">
          {t("discovery:projects.count", { count: rows.length })}
        </span>
      </div>
      {projects.isPending ? (
        <div className="flex flex-col gap-2 px-4">
          <Skeleton className="h-6" />
          <Skeleton className="h-6" />
        </div>
      ) : (
        <DataList
          className="flex-1"
          label={t("discovery:projects.label")}
          rows={rows}
          columns={columns}
          getRowId={(p) => p.id}
          defaultSort={{ columnId: "found", direction: "desc" }}
          empty={
            <EmptyState
              icon={FolderSearch}
              title={t("discovery:projects.empty")}
              description={t("discovery:projects.emptyDescription")}
            />
          }
        />
      )}
    </div>
  );
}

function VolumeRow({ volume }: { volume: DiscoveryVolume }) {
  const { t } = useTranslation();
  const format = useFormat();
  const queryClient = useQueryClient();
  const onError = useAppErrorHandler();
  const toggle = useMutation({
    mutationFn: (included: boolean) => ipc.discovery.setVolumeIncluded(volume.id, included),
    onError,
    onSettled: () => queryClient.invalidateQueries({ queryKey: queryKeys.discovery.volumes() }),
  });
  const details = [
    t(`discovery:volumes.kinds.${volume.kind}`),
    volume.fileSystem,
    volume.ssd === null ? null : t(volume.ssd ? "discovery:volumes.ssd" : "discovery:volumes.hdd"),
    volume.present
      ? t("discovery:volumes.space", {
          free: format.bytes(volume.free),
          total: format.bytes(volume.total),
        })
      : t("discovery:volumes.absent"),
    volume.lastScannedAt
      ? t("discovery:volumes.lastScanned", { when: format.relative(volume.lastScannedAt) })
      : t("discovery:volumes.neverScanned"),
  ].filter(Boolean);
  return (
    <li className="border-border border-b py-2 last:border-b-0">
      <Switch
        checked={volume.included}
        disabled={toggle.isPending}
        onCheckedChange={(included) => {
          toggle.mutate(included);
        }}
        label={
          volume.label
            ? t("discovery:volumes.nameWithLabel", { root: volume.root, label: volume.label })
            : volume.root
        }
        description={details.join(" · ")}
      />
    </li>
  );
}

function VolumesSection() {
  const { t } = useTranslation();
  const volumes = useQuery({
    queryKey: queryKeys.discovery.volumes(),
    queryFn: ipc.discovery.volumes,
  });
  if (volumes.isError) {
    return <ErrorState error={volumes.error} onRetry={() => void volumes.refetch()} />;
  }
  return (
    <div className="flex flex-col gap-2 overflow-auto px-4 py-3">
      <p className="text-muted text-xs">{t("discovery:volumes.hint")}</p>
      <ul aria-label={t("discovery:volumes.label")}>
        {(volumes.data ?? []).map((volume) => (
          <VolumeRow key={volume.id} volume={volume} />
        ))}
      </ul>
    </div>
  );
}

function HistorySection() {
  const { t } = useTranslation();
  const format = useFormat();
  const runs = useQuery({ queryKey: queryKeys.discovery.runs(), queryFn: ipc.discovery.runs });
  const columns: Column<DiscoveryRun>[] = [
    {
      id: "started",
      header: t("discovery:history.columns.started"),
      width: 170,
      sortValue: (r) => r.startedAt,
      cell: (r) => format.dateTime(r.startedAt, { dateStyle: "medium", timeStyle: "short" }),
    },
    {
      id: "status",
      header: t("discovery:history.columns.status"),
      width: 110,
      cell: (r) => (
        <Badge
          tone={r.status === "completed" ? "success" : r.status === "failed" ? "danger" : "neutral"}
        >
          {t(`discovery:history.status.${r.status}`)}
        </Badge>
      ),
    },
    {
      id: "duration",
      header: t("discovery:history.columns.duration"),
      width: 100,
      align: "end",
      cell: (r) => (r.finishedAt ? format.duration(r.finishedAt - r.startedAt) : ""),
    },
    ...(["visited", "repos", "github", "projects", "denied"] as const).map(
      (key): Column<DiscoveryRun> => ({
        id: key,
        header: t(`discovery:history.columns.${key}`),
        width: 100,
        align: "end",
        sortValue: (r) => r[key],
        cell: (r) => <span className="tabular-nums">{format.number(r[key])}</span>,
      }),
    ),
  ];
  if (runs.isError) {
    return <ErrorState error={runs.error} onRetry={() => void runs.refetch()} />;
  }
  return (
    <DataList
      className="flex-1"
      label={t("discovery:history.label")}
      rows={runs.data ?? []}
      columns={columns}
      getRowId={(r) => r.id}
      empty={<EmptyState icon={Radar} title={t("discovery:history.empty")} />}
    />
  );
}

/** Project discovery: progress, found projects, drives and scan history. */
export function DiscoveryView() {
  const { t } = useTranslation();
  const [section, setSection] = useState<Section>("projects");
  const { data: status } = useDiscoveryStatus();
  const paused = useScanPaused(status);
  return (
    <div className="flex h-full flex-col">
      <ViewHeader
        icon={Radar}
        title={t("discovery:title")}
        description={t("discovery:description")}
        actions={<ScanActions />}
      />
      {status?.progress && <ScanProgress progress={status.progress} paused={paused} />}
      <Tabs
        className="min-h-0 flex-1"
        label={t("discovery:tabs.label")}
        value={section}
        onValueChange={setSection}
        items={[
          { value: "projects", label: t("discovery:tabs.projects") },
          { value: "volumes", label: t("discovery:tabs.volumes") },
          { value: "history", label: t("discovery:tabs.history") },
        ]}
      >
        <TabsContent value="projects" className="flex min-h-0 flex-1 flex-col">
          <ProjectsSection />
        </TabsContent>
        <TabsContent value="volumes" className="flex min-h-0 flex-1 flex-col">
          <VolumesSection />
        </TabsContent>
        <TabsContent value="history" className="flex min-h-0 flex-1 flex-col">
          <HistorySection />
        </TabsContent>
      </Tabs>
    </div>
  );
}
