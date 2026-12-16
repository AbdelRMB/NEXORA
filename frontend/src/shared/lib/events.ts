// Backend events forwarded by the Go event bridge. Each event updates or
// invalidates the queries it concerns, so views never poll.
import type { QueryClient } from "@tanstack/react-query";

import i18n from "@/shared/i18n";
import {
  type DatabaseDamaged,
  type DiscoveryCompleted,
  type DiscoveryFailed,
  type DiscoveryStarted,
  Events,
  type GitCommitCreated,
  type GitHubAccountChanged,
  type GitHubConnectionChanged,
  type GitHubRateLimit,
  type GitHubRepositoriesChanged,
  type GitOperationCompleted,
  type GitRemotesChanged,
  type GitStatusChanged,
  type Job,
  type JobFinished,
  type JobProgress,
  type LanguagesDetected,
  type ProjectOpened,
  type ProjectsDiscovered,
  type ProjectsMissing,
  type ProjectsVerified,
  type RootCompleted,
  type SettingsChanged,
  type TerminalCloseRequested,
} from "@/shared/lib/bindings";
import type { DiscoveryProgress, DiscoveryStatus } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { toast } from "@/shared/ui/toast-store";

export interface BackendEvents {
  "app.ready": { version: string };
  "app.resync": Record<string, never>;
  "app.databaseDamaged": DatabaseDamaged;
  "projects.opened": ProjectOpened;
  "settings.changed": SettingsChanged;
  "jobs.progress": JobProgress;
  "jobs.finished": JobFinished;
  "discovery.started": DiscoveryStarted;
  "discovery.progress": DiscoveryProgress;
  "discovery.rootCompleted": RootCompleted;
  "discovery.projectsDiscovered": ProjectsDiscovered;
  "discovery.projectsMissing": ProjectsMissing;
  "discovery.projectsVerified": ProjectsVerified;
  "discovery.languagesDetected": LanguagesDetected;
  "discovery.completed": DiscoveryCompleted;
  "discovery.failed": DiscoveryFailed;
  "git.statusChanged": GitStatusChanged;
  "git.remotesChanged": GitRemotesChanged;
  "git.commitCreated": GitCommitCreated;
  "git.operationCompleted": GitOperationCompleted;
  "github.accountChanged": GitHubAccountChanged;
  "github.connectionChanged": GitHubConnectionChanged;
  "github.rateLimited": GitHubRateLimit;
  "github.repositoriesChanged": GitHubRepositoriesChanged;
  "terminal.closeRequested": TerminalCloseRequested;
}

export type BackendEventName = keyof BackendEvents;

/** Subscribes to one backend event. Returns the unsubscribe function. */
export function onBackendEvent<E extends BackendEventName>(
  name: E,
  callback: (data: BackendEvents[E]) => void,
): () => void {
  return Events.On(name, (event: { data: unknown }) => {
    callback(event.data as BackendEvents[E]);
  });
}

function upsertJob(jobs: Job[] | undefined, progress: JobProgress): Job[] {
  const list = jobs ?? [];
  const index = list.findIndex((job) => job.id === progress.id);
  const updated: Job = {
    id: progress.id,
    kind: progress.kind,
    state: progress.state,
    done: progress.done,
    total: progress.total,
    createdAt: index >= 0 ? (list[index]?.createdAt ?? Date.now()) : Date.now(),
    ...(progress.phase === undefined ? {} : { phase: progress.phase }),
    ...(progress.message === undefined ? {} : { message: progress.message }),
  };
  return index >= 0 ? list.map((job, i) => (i === index ? updated : job)) : [...list, updated];
}

/**
 * Connects backend events to the query cache. Returns a cleanup function.
 */
export function bindBackendEvents(queryClient: QueryClient): () => void {
  const subscriptions = [
    onBackendEvent("settings.changed", ({ keys }) => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.settings.all });
      if (keys?.includes("git.path")) {
        // Another git may now be used.
        void queryClient.invalidateQueries({ queryKey: queryKeys.git.all });
      }
      if (keys?.some((key) => key.startsWith("terminal.customShell"))) {
        void queryClient.invalidateQueries({ queryKey: queryKeys.terminal.all });
      }
      if (keys?.some((key) => key.startsWith("editor."))) {
        void queryClient.invalidateQueries({ queryKey: queryKeys.projects.editors() });
      }
    }),
    onBackendEvent("git.statusChanged", ({ projectIds }) => {
      for (const id of projectIds ?? []) {
        void queryClient.invalidateQueries({ queryKey: queryKeys.git.details(id) });
        void queryClient.invalidateQueries({ queryKey: [...queryKeys.git.project(id), "diff"] });
      }
    }),
    ...(["git.operationCompleted", "git.commitCreated", "git.remotesChanged"] as const).map(
      (name) =>
        onBackendEvent(name, ({ projectId }) => {
          void queryClient.invalidateQueries({ queryKey: queryKeys.git.project(projectId) });
          void queryClient.invalidateQueries({ queryKey: queryKeys.projects.all });
        }),
    ),
    ...(["github.accountChanged", "github.repositoriesChanged"] as const).map((name) =>
      onBackendEvent(name, () => {
        void queryClient.invalidateQueries({ queryKey: queryKeys.github.all });
      }),
    ),
    ...(["github.connectionChanged", "github.rateLimited"] as const).map((name) =>
      onBackendEvent(name, () => {
        void queryClient.invalidateQueries({ queryKey: queryKeys.github.status() });
      }),
    ),
    onBackendEvent("jobs.progress", (progress) => {
      queryClient.setQueryData<Job[]>(queryKeys.jobs.all, (jobs) => upsertJob(jobs, progress));
    }),
    onBackendEvent("jobs.finished", (finished) => {
      queryClient.setQueryData<Job[]>(queryKeys.jobs.all, (jobs) =>
        jobs?.filter((job) => job.id !== finished.id),
      );
    }),
    onBackendEvent("discovery.progress", (progress) => {
      queryClient.setQueryData<DiscoveryStatus>(queryKeys.discovery.status(), (status) => ({
        running: true,
        jobId: status?.jobId ?? "",
        jobState: status?.jobState ?? "running",
        progress,
      }));
    }),
    ...(
      [
        "discovery.projectsDiscovered",
        "discovery.projectsMissing",
        "discovery.projectsVerified",
        "discovery.languagesDetected",
        "projects.opened",
        "git.statusChanged",
      ] as const
    ).map((name) =>
      onBackendEvent(name, () => {
        void queryClient.invalidateQueries({ queryKey: queryKeys.projects.all });
      }),
    ),
    ...(["discovery.started", "discovery.completed", "discovery.failed"] as const).map((name) =>
      onBackendEvent(name, () => {
        void queryClient.invalidateQueries({ queryKey: queryKeys.discovery.all });
        void queryClient.invalidateQueries({ queryKey: queryKeys.projects.all });
      }),
    ),
    onBackendEvent("discovery.rootCompleted", () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.discovery.volumes() });
    }),
    onBackendEvent("app.databaseDamaged", (event) => {
      // Persistent: the user should restore a backup (Settings › General).
      toast.error(i18n.t(`common:errors.${event.code}`));
    }),
    onBackendEvent("app.resync", () => {
      // Events were lost: reload everything that is displayed.
      void queryClient.invalidateQueries();
    }),
  ];
  return () => {
    for (const unsubscribe of subscriptions) unsubscribe();
  };
}
