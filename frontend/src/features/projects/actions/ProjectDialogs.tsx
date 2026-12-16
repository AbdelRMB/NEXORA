import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { ipc, type ProjectSummary } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  Button,
  Checkbox,
  ConfirmDialog,
  Dialog,
  Field,
  Input,
  toast,
  useAppErrorHandler,
  useErrorMessage,
} from "@/shared/ui";

import { useProjectDialogs } from "./dialogs-store";

/** "Remove from NEXORA": the folders stay on the disk. */
function RemoveDialog({ projects }: { projects: ProjectSummary[] }) {
  const { t } = useTranslation();
  const close = useProjectDialogs((s) => s.close);
  const queryClient = useQueryClient();
  const onError = useAppErrorHandler();
  const [forget, setForget] = useState(true);
  const remove = useMutation({
    mutationFn: () =>
      ipc.projects.remove(
        projects.map((p) => p.id),
        forget,
      ),
    onError,
    onSuccess: () => {
      toast.success(t("projects:remove.done", { count: projects.length }));
      close();
    },
    onSettled: () => queryClient.invalidateQueries({ queryKey: queryKeys.projects.all }),
  });
  const first = projects[0];
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) close();
      }}
      title={
        projects.length === 1 && first
          ? t("projects:remove.titleOne", { name: first.title })
          : t("projects:remove.titleMany", { count: projects.length })
      }
      description={t("projects:remove.description")}
      footer={
        <>
          <Button variant="ghost" onClick={close}>
            {t("ui:confirm.cancel")}
          </Button>
          <Button
            variant="primary"
            loading={remove.isPending}
            onClick={() => {
              remove.mutate();
            }}
          >
            {t("projects:remove.confirm")}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-3 text-sm">
        <p>{t("projects:remove.files")}</p>
        <Checkbox
          checked={forget}
          onCheckedChange={setForget}
          label={t("projects:remove.forget")}
        />
        <p className="text-faint text-xs">{t("projects:remove.later")}</p>
      </div>
    </Dialog>
  );
}

/** Creates a tag and gives it to the projects. */
function NewTagDialog({ projects }: { projects: ProjectSummary[] }) {
  const { t } = useTranslation();
  const close = useProjectDialogs((s) => s.close);
  const queryClient = useQueryClient();
  const errorMessage = useErrorMessage();
  const [name, setName] = useState("");
  const create = useMutation({
    mutationFn: () =>
      ipc.projects.createTag(
        name,
        "",
        projects.map((p) => p.id),
      ),
    onSuccess: () => {
      close();
    },
    onSettled: () => queryClient.invalidateQueries({ queryKey: queryKeys.projects.all }),
  });
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) close();
      }}
      size="sm"
      title={t("projects:tags.newTitle")}
      footer={
        <>
          <Button variant="ghost" onClick={close}>
            {t("ui:confirm.cancel")}
          </Button>
          <Button
            variant="primary"
            type="submit"
            form="nexora-new-tag"
            disabled={name.trim() === ""}
            loading={create.isPending}
          >
            {t("projects:tags.create")}
          </Button>
        </>
      }
    >
      <form
        id="nexora-new-tag"
        onSubmit={(event) => {
          event.preventDefault();
          if (name.trim() !== "") create.mutate();
        }}
      >
        <Field
          label={t("projects:tags.name")}
          {...(create.error ? { error: errorMessage(create.error) } : {})}
        >
          {(props) => (
            <Input
              {...props}
              autoFocus
              maxLength={40}
              value={name}
              onChange={(event) => {
                setName(event.target.value);
              }}
            />
          )}
        </Field>
      </form>
    </Dialog>
  );
}

/** "Delete from this computer": the folder goes to the recycle bin. */
function DeleteDialog({ project }: { project: ProjectSummary }) {
  const { t } = useTranslation();
  const close = useProjectDialogs((s) => s.close);
  const queryClient = useQueryClient();
  const onError = useAppErrorHandler();
  const remove = useMutation({
    mutationFn: () => ipc.discovery.deleteFromDisk(project.id),
    onError,
    onSuccess: () => {
      toast.success(t("projects:delete.done", { name: project.title }));
    },
    onSettled: () => queryClient.invalidateQueries({ queryKey: queryKeys.projects.all }),
  });
  return (
    <ConfirmDialog
      open
      onOpenChange={(open) => {
        if (!open) close();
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
  );
}

/** The dialogs of the project menus; render once per view. */
export function ProjectDialogs() {
  const { remove, newTag, deleteFromDisk } = useProjectDialogs();
  return (
    <>
      {remove && <RemoveDialog projects={remove} />}
      {newTag && <NewTagDialog projects={newTag} />}
      {deleteFromDisk && <DeleteDialog project={deleteFromDisk} />}
    </>
  );
}
