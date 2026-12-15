// Backend events forwarded by the Go event bridge. Each event updates or
// invalidates the queries it concerns, so views never poll.
import type { QueryClient } from "@tanstack/react-query";

import {
  Events,
  type Job,
  type JobFinished,
  type JobProgress,
  type SettingsChanged,
} from "@/shared/lib/bindings";
import { queryKeys } from "@/shared/lib/query-keys";

export interface BackendEvents {
  "app.ready": { version: string };
  "app.resync": Record<string, never>;
  "settings.changed": SettingsChanged;
  "jobs.progress": JobProgress;
  "jobs.finished": JobFinished;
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
    onBackendEvent("settings.changed", () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.settings.all });
    }),
    onBackendEvent("jobs.progress", (progress) => {
      queryClient.setQueryData<Job[]>(queryKeys.jobs.all, (jobs) => upsertJob(jobs, progress));
    }),
    onBackendEvent("jobs.finished", (finished) => {
      queryClient.setQueryData<Job[]>(queryKeys.jobs.all, (jobs) =>
        jobs?.filter((job) => job.id !== finished.id),
      );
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
