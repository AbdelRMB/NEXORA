import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { useAppErrorHandler } from "@/shared/ui";

export function useDiscoveryStatus() {
  return useQuery({ queryKey: queryKeys.discovery.status(), queryFn: ipc.discovery.status });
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
