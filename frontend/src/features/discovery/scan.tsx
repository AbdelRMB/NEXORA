import { useMutation, useQueryClient } from "@tanstack/react-query";
import { FolderPlus, RefreshCw } from "lucide-react";
import { useTranslation } from "react-i18next";

import { ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { Button, toast, useAppErrorHandler } from "@/shared/ui";

import { useDiscoveryStatus, useScanControl } from "./hooks";

/** Looks for the GitHub repositories again, without restarting NEXORA. */
export function RefreshButton() {
  const { t } = useTranslation();
  const { data: status } = useDiscoveryStatus();
  const control = useScanControl();
  const running = status?.running ?? false;
  return (
    <Button
      icon={RefreshCw}
      size="sm"
      variant="secondary"
      loading={running || control.isPending}
      onClick={() => {
        control.mutate("start");
      }}
    >
      {running ? t("projects:refreshing") : t("projects:refresh")}
    </Button>
  );
}

/** Adds any folder as a project, GitHub or not. */
export function AddFolderButton() {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const onError = useAppErrorHandler();
  const add = useMutation({
    mutationFn: async () => {
      const path = await ipc.dialogs.chooseFolder(t("projects:add.dialogTitle"));
      if (path === null) return null;
      const id = await ipc.discovery.addProject(path);
      // Reads its Git status at once; a folder without Git just fails.
      void ipc.git.status(id).catch(() => undefined);
      return path;
    },
    onError,
    onSuccess: (path) => {
      if (path !== null) toast.success(t("projects:add.done"));
    },
    onSettled: () => queryClient.invalidateQueries({ queryKey: queryKeys.projects.all }),
  });
  return (
    <Button
      icon={FolderPlus}
      size="sm"
      variant="primary"
      loading={add.isPending}
      onClick={() => {
        add.mutate();
      }}
    >
      {t("projects:add.action")}
    </Button>
  );
}
