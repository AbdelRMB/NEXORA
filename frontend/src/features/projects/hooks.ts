import {
  keepPreviousData,
  useInfiniteQuery,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";

import { ipc, type ProjectQuery } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { useAppErrorHandler } from "@/shared/ui";

/** One page of the catalogue. The previous page stays shown while the next loads. */
export function useProjects(query: ProjectQuery = {}) {
  return useQuery({
    queryKey: queryKeys.projects.list(query),
    queryFn: () => ipc.projects.list(query),
    placeholderData: keepPreviousData,
  });
}

/**
 * The whole catalogue matching query, read page by page (1,000 projects per
 * page): the next page is loaded on demand.
 */
export function useProjectPages(query: ProjectQuery = {}) {
  return useInfiniteQuery({
    queryKey: queryKeys.projects.pages(query),
    queryFn: ({ pageParam }) => ipc.projects.list({ ...query, offset: pageParam }),
    initialPageParam: 0,
    getNextPageParam: (last) => (last.hasMore ? last.offset + last.items.length : undefined),
    placeholderData: keepPreviousData,
  });
}

/** One project, whatever its status. */
export function useProject(id: string) {
  return useQuery({ queryKey: queryKeys.projects.detail(id), queryFn: () => ipc.projects.get(id) });
}

/** Whether git can be used. Checked once per session. */
export function useGitInfo() {
  return useQuery({ queryKey: queryKeys.git.info(), queryFn: ipc.git.info, staleTime: Infinity });
}

/** Marks a project as favorite (pinned in the sidebar), or not. */
export function useSetFavorite() {
  const queryClient = useQueryClient();
  const onError = useAppErrorHandler();
  return useMutation({
    mutationFn: ({ id, favorite }: { id: string; favorite: boolean }) =>
      ipc.projects.setFavorite(id, favorite),
    onError,
    onSettled: () => queryClient.invalidateQueries({ queryKey: queryKeys.projects.all }),
  });
}
