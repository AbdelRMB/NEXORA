import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { type DiscoveryStatus, ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { useAppErrorHandler } from "@/shared/ui";

export function useDiscoveryStatus() {
  return useQuery({ queryKey: queryKeys.discovery.status(), queryFn: ipc.discovery.status });
}

/** Whether the running scan is paused, from the state of its background job. */
export function useScanPaused(status: DiscoveryStatus | undefined): boolean {
  const jobs = useQuery({ queryKey: queryKeys.jobs.all, queryFn: ipc.jobs.list });
  if (!status?.running) return false;
  const job = jobs.data?.find((entry) => entry.id === status.jobId);
  return (job?.state ?? status.jobState) === "paused";
}

export type ScanAction = "start" | "pause" | "resume" | "cancel";

/** Starts, pauses, resumes or cancels the scan. */
export function useScanControl() {
  const queryClient = useQueryClient();
  const onError = useAppErrorHandler();
  return useMutation({
    mutationFn: async (action: ScanAction) => {
      await ipc.discovery[action]();
    },
    onError,
    onSettled: async () => {
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: queryKeys.discovery.status() }),
        queryClient.invalidateQueries({ queryKey: queryKeys.jobs.all }),
      ]);
    },
  });
}
