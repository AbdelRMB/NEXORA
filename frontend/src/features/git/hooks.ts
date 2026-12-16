import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";

import { toAppError } from "@/shared/lib/errors";
import { ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { toast, useAppErrorHandler, useErrorMessage } from "@/shared/ui";

/** Everything the Git view shows besides the changes. */
export function useGitDetails(projectId: string) {
  return useQuery({
    queryKey: queryKeys.git.details(projectId),
    queryFn: () => ipc.git.details(projectId),
  });
}

export function useGitBranches(projectId: string, enabled = true) {
  return useQuery({
    queryKey: queryKeys.git.branches(projectId),
    queryFn: () => ipc.git.branches(projectId),
    enabled,
  });
}

/** Reloads what was read from the repository (after an operation). */
export function useGitRefresh(projectId: string) {
  const queryClient = useQueryClient();
  return useCallback(
    () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: queryKeys.git.project(projectId) }),
        queryClient.invalidateQueries({ queryKey: queryKeys.projects.all }),
      ]),
    [queryClient, projectId],
  );
}

/** What git printed (hooks included) with an error, or "". */
export function gitOutput(error: unknown): string {
  const output = toAppError(error).params.output;
  return typeof output === "string" ? output : "";
}

/** The last lines of a git output, for a toast. */
function tail(output: string, lines = 4): string {
  return output.split("\n").slice(-lines).join("\n");
}

/**
 * An operation on the repository: errors go to the default handler unless
 * onError returns true (the caller handled them, e.g. with a dialog).
 */
export function useGitMutation<V, R = void>(
  projectId: string,
  fn: (vars: V) => Promise<R>,
  options: {
    onSuccess?: (result: R, vars: V) => void;
    onError?: (error: unknown, vars: V) => boolean;
  } = {},
) {
  const refresh = useGitRefresh(projectId);
  const onAppError = useAppErrorHandler();
  const message = useErrorMessage();
  return useMutation({
    mutationFn: fn,
    onSuccess: (result, vars) => {
      options.onSuccess?.(result, vars);
    },
    onError: (error, vars) => {
      if (options.onError?.(error, vars) === true) return;
      const output = gitOutput(error);
      // What git said helps: a hook that refused, a rejected push.
      if (output === "") onAppError(error);
      else toast.error(message(error), { description: tail(output), persistent: true });
    },
    onSettled: () => refresh(),
  });
}
