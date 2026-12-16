import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";

import { ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { useAppErrorHandler } from "@/shared/ui";

export function useGitHubStatus() {
  return useQuery({ queryKey: queryKeys.github.status(), queryFn: () => ipc.github.status() });
}

export function useGitHubRepositories() {
  return useQuery({
    queryKey: queryKeys.github.repositories(),
    queryFn: () => ipc.github.repositories(),
  });
}

export function useGitHubProject(projectId: string) {
  return useQuery({
    queryKey: queryKeys.github.project(projectId),
    queryFn: () => ipc.github.project(projectId),
    retry: false,
  });
}

/** Reloads everything read from GitHub and the projects. */
export function useGitHubRefresh() {
  const queryClient = useQueryClient();
  return useCallback(
    () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: queryKeys.github.all }),
        queryClient.invalidateQueries({ queryKey: queryKeys.projects.all }),
        queryClient.invalidateQueries({ queryKey: queryKeys.git.all }),
      ]),
    [queryClient],
  );
}

/** A GitHub operation: errors go to the default handler unless onError returns true. */
export function useGitHubMutation<V, R = void>(
  fn: (vars: V) => Promise<R>,
  options: {
    onSuccess?: (result: R, vars: V) => void;
    onError?: (error: unknown, vars: V) => boolean;
  } = {},
) {
  const refresh = useGitHubRefresh();
  const onAppError = useAppErrorHandler();
  return useMutation({
    mutationFn: fn,
    onSuccess: (result, vars) => {
      options.onSuccess?.(result, vars);
    },
    onError: (error, vars) => {
      if (options.onError?.(error, vars) !== true) onAppError(error);
    },
    onSettled: () => refresh(),
  });
}
