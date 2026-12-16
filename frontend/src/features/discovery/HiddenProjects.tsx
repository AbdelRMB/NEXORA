import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Eye } from "lucide-react";
import { useTranslation } from "react-i18next";

import { ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { Button, RelativeTime, toast, useAppErrorHandler } from "@/shared/ui";

/** Folders hidden with "Hide in NEXORA", with restoration. */
export function HiddenProjects() {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const onError = useAppErrorHandler();
  const hidden = useQuery({
    queryKey: queryKeys.discovery.ignored(),
    queryFn: ipc.discovery.ignoredPaths,
  });
  const restore = useMutation({
    mutationFn: (key: string) => ipc.discovery.restoreIgnored(key),
    onError,
    onSuccess: (id) => {
      toast.success(id === "" ? t("discovery:hidden.forgotten") : t("discovery:hidden.restored"));
    },
    onSettled: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: queryKeys.discovery.ignored() }),
        queryClient.invalidateQueries({ queryKey: queryKeys.projects.all }),
      ]),
  });
  const list = hidden.data ?? [];
  if (list.length === 0) {
    return <p className="text-faint text-xs">{t("discovery:hidden.none")}</p>;
  }
  return (
    <ul className="border-border divide-border divide-y rounded-md border">
      {list.map((item) => (
        <li key={item.key} className="flex items-center gap-2 px-2 py-1.5">
          <span className="flex min-w-0 flex-1 flex-col">
            <span data-selectable className="truncate font-mono text-xs" title={item.path}>
              {item.path}
            </span>
            <span className="text-faint text-2xs">
              <RelativeTime date={item.createdAt} />
            </span>
          </span>
          <Button
            size="xs"
            variant="secondary"
            icon={Eye}
            disabled={restore.isPending}
            onClick={() => {
              restore.mutate(item.key);
            }}
          >
            {t("discovery:hidden.restore")}
          </Button>
        </li>
      ))}
    </ul>
  );
}
