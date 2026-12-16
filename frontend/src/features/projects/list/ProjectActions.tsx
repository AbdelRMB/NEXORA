import { useMutation, useQueryClient } from "@tanstack/react-query";
import { EyeOff, FolderSearch, MoreHorizontal, SquareTerminal, Trash2 } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { terminalController } from "@/features/terminal";
import { ipc, type ProjectSummary } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { ConfirmDialog, DropdownMenu, IconButton, toast, useAppErrorHandler } from "@/shared/ui";

type Pending = "delete" | "ignore" | null;

/**
 * Menu of a project row: open a terminal in its folder, exclude its folder,
 * hide it, or delete it from the disk.
 */
export function ProjectActions({ project }: { project: ProjectSummary }) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const onError = useAppErrorHandler();
  const [pending, setPending] = useState<Pending>(null);
  const refresh = () => queryClient.invalidateQueries({ queryKey: queryKeys.projects.all });
  const remove = useMutation({
    mutationFn: () => ipc.discovery.deleteFromDisk(project.id),
    onError,
    onSuccess: () => {
      toast.success(t("projects:delete.done", { name: project.title }));
    },
    onSettled: refresh,
  });
  const ignore = useMutation({
    mutationFn: () => ipc.discovery.ignoreProject(project.id),
    onError,
    onSuccess: () => {
      toast.success(t("projects:ignore.done", { name: project.title }));
    },
    onSettled: refresh,
  });
  const exclude = useMutation({
    mutationFn: () => ipc.discovery.excludePath(project.path),
    onError,
    onSuccess: () => {
      toast.success(t("projects:exclude.done"));
    },
  });
  const missing = project.status !== "active";
  return (
    // Clicks in the menu must not select or open the row.
    <span
      role="presentation"
      onClick={(event) => {
        event.stopPropagation();
      }}
      onDoubleClick={(event) => {
        event.stopPropagation();
      }}
    >
      <DropdownMenu
        align="end"
        trigger={
          <IconButton
            icon={MoreHorizontal}
            size="xs"
            label={t("projects:actions", { name: project.title })}
          />
        }
        items={[
          {
            kind: "item",
            id: "terminal",
            icon: SquareTerminal,
            disabled: missing,
            label: t("projects:terminal.action"),
            onSelect: () => {
              void terminalController.openInProject({ id: project.id, title: project.title });
            },
          },
          { kind: "separator", id: "sep-open" },
          {
            kind: "item",
            id: "exclude",
            icon: FolderSearch,
            label: t("projects:exclude.action"),
            onSelect: () => {
              exclude.mutate();
            },
          },
          {
            kind: "item",
            id: "ignore",
            icon: EyeOff,
            label: t("projects:ignore.action"),
            onSelect: () => {
              setPending("ignore");
            },
          },
          { kind: "separator", id: "sep" },
          {
            kind: "item",
            id: "delete",
            icon: Trash2,
            danger: true,
            disabled: missing,
            label: t("projects:delete.action"),
            onSelect: () => {
              setPending("delete");
            },
          },
        ]}
      />
      <ConfirmDialog
        open={pending === "delete"}
        onOpenChange={(open) => {
          if (!open) setPending(null);
        }}
        title={t("projects:delete.title", { name: project.title })}
        description={project.path}
        consequences={[
          t("projects:delete.recycleBin"),
          t("projects:delete.localWork"),
          t("projects:delete.github"),
        ]}
        confirmationText={project.name}
        confirmLabel={t("projects:delete.confirm")}
        onConfirm={() => remove.mutateAsync()}
      />
      <ConfirmDialog
        open={pending === "ignore"}
        onOpenChange={(open) => {
          if (!open) setPending(null);
        }}
        title={t("projects:ignore.title", { name: project.title })}
        description={t("projects:ignore.description")}
        consequences={[t("projects:ignore.consequence")]}
        confirmLabel={t("projects:ignore.action")}
        onConfirm={() => ignore.mutateAsync()}
      />
    </span>
  );
}
