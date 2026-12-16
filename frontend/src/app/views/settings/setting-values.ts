import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { ipc, type SettingValues } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { useAppErrorHandler } from "@/shared/ui";

/** Reads the settings and saves one value at a time (errors in a toast). */
export function useSettingValues() {
  const queryClient = useQueryClient();
  const onError = useAppErrorHandler();
  const query = useQuery({ queryKey: queryKeys.settings.all, queryFn: ipc.settings.getAll });
  const mutation = useMutation({
    mutationFn: (values: SettingValues) => ipc.settings.set(values),
    onError,
    onSettled: () => queryClient.invalidateQueries({ queryKey: queryKeys.settings.all }),
  });
  return {
    values: query.data ?? {},
    set: (key: string, value: unknown) => {
      mutation.mutate({ [key]: value });
    },
  };
}

export const str = (v: unknown) => (typeof v === "string" ? v : "");
export const num = (v: unknown, fallback: number) => (typeof v === "number" ? v : fallback);
export const bool = (v: unknown, fallback: boolean) => (typeof v === "boolean" ? v : fallback);
