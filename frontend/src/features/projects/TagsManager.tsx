import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Merge, Pencil, Trash2 } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { ipc, type Tag } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  Button,
  ConfirmDialog,
  Dialog,
  Field,
  IconButton,
  Input,
  Select,
  useAppErrorHandler,
  useErrorMessage,
} from "@/shared/ui";

import { useTags } from "./actions/commands";

function useRefresh() {
  const queryClient = useQueryClient();
  return () => queryClient.invalidateQueries({ queryKey: queryKeys.projects.all });
}

/** Rename and recolour a tag, for every project. */
function EditTag({ tag, onClose }: { tag: Tag; onClose: () => void }) {
  const { t } = useTranslation();
  const refresh = useRefresh();
  const errorMessage = useErrorMessage();
  const [name, setName] = useState(tag.name);
  const [color, setColor] = useState(tag.color);
  const save = useMutation({
    mutationFn: () => ipc.projects.updateTag(tag.id, name, color),
    onSuccess: onClose,
    onSettled: refresh,
  });
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      size="sm"
      title={t("discovery:tags.editTitle", { name: tag.name })}
      footer={
        <Button
          variant="primary"
          type="submit"
          form="nexora-edit-tag"
          disabled={name.trim() === ""}
          loading={save.isPending}
        >
          {t("discovery:tags.save")}
        </Button>
      }
    >
      <form
        id="nexora-edit-tag"
        className="flex flex-col gap-3"
        onSubmit={(event) => {
          event.preventDefault();
          save.mutate();
        }}
      >
        <Field
          label={t("discovery:tags.name")}
          {...(save.error ? { error: errorMessage(save.error) } : {})}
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
        <Field label={t("discovery:tags.color")}>
          {(props) => (
            <Input
              {...props}
              type="color"
              value={color || "#5b5bd6"}
              onChange={(event) => {
                setColor(event.target.value);
              }}
              className="h-8 w-16 p-1"
            />
          )}
        </Field>
      </form>
    </Dialog>
  );
}

/** Merge a tag into another one. */
function MergeTag({ tag, tags, onClose }: { tag: Tag; tags: Tag[]; onClose: () => void }) {
  const { t } = useTranslation();
  const refresh = useRefresh();
  const onError = useAppErrorHandler();
  const others = tags.filter((x) => x.id !== tag.id);
  const [target, setTarget] = useState(others[0]?.id ?? "");
  const merge = useMutation({
    mutationFn: () => ipc.projects.mergeTags(tag.id, target),
    onError,
    onSuccess: onClose,
    onSettled: refresh,
  });
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      size="sm"
      title={t("discovery:tags.mergeTitle", { name: tag.name })}
      description={t("discovery:tags.mergeDescription")}
      footer={
        <Button
          variant="primary"
          disabled={target === ""}
          loading={merge.isPending}
          onClick={() => {
            merge.mutate();
          }}
        >
          {t("discovery:tags.mergeConfirm")}
        </Button>
      }
    >
      <Field label={t("discovery:tags.mergeInto")}>
        {({ id }) => (
          <Select
            id={id}
            label={t("discovery:tags.mergeInto")}
            value={target}
            onValueChange={setTarget}
            options={others.map((x) => ({ value: x.id, label: x.name }))}
            className="w-full"
          />
        )}
      </Field>
    </Dialog>
  );
}

/** The tags of the catalogue: rename, recolour, merge, delete. */
export function TagsManager() {
  const { t } = useTranslation();
  const tags = useTags();
  const refresh = useRefresh();
  const onError = useAppErrorHandler();
  const [editing, setEditing] = useState<Tag | null>(null);
  const [merging, setMerging] = useState<Tag | null>(null);
  const [deleting, setDeleting] = useState<Tag | null>(null);
  const remove = useMutation({
    mutationFn: (id: string) => ipc.projects.deleteTag(id),
    onError,
    onSettled: refresh,
  });
  const list = tags.data ?? [];
  if (list.length === 0) return <p className="text-faint text-xs">{t("discovery:tags.none")}</p>;
  return (
    <>
      <ul className="border-border divide-border divide-y rounded-md border">
        {list.map((tag) => (
          <li key={tag.id} className="flex items-center gap-2 px-2 py-1.5">
            <span
              aria-hidden
              className="size-3 rounded-full"
              style={{ background: tag.color || "var(--nx-border-strong)" }}
            />
            <span className="flex-1 truncate text-sm" data-selectable>
              {tag.name}
            </span>
            <span className="text-faint text-xs">
              {t("discovery:tags.projects", { count: tag.projects })}
            </span>
            <IconButton
              size="xs"
              icon={Pencil}
              label={t("discovery:tags.edit", { name: tag.name })}
              onClick={() => {
                setEditing(tag);
              }}
            />
            <IconButton
              size="xs"
              icon={Merge}
              disabled={list.length < 2}
              label={t("discovery:tags.merge", { name: tag.name })}
              onClick={() => {
                setMerging(tag);
              }}
            />
            <IconButton
              size="xs"
              icon={Trash2}
              label={t("discovery:tags.delete", { name: tag.name })}
              onClick={() => {
                setDeleting(tag);
              }}
            />
          </li>
        ))}
      </ul>
      {editing && (
        <EditTag
          tag={editing}
          onClose={() => {
            setEditing(null);
          }}
        />
      )}
      {merging && (
        <MergeTag
          tag={merging}
          tags={list}
          onClose={() => {
            setMerging(null);
          }}
        />
      )}
      <ConfirmDialog
        open={deleting !== null}
        onOpenChange={(open) => {
          if (!open) setDeleting(null);
        }}
        title={t("discovery:tags.deleteTitle", { name: deleting?.name ?? "" })}
        consequences={[t("discovery:tags.deleteConsequence", { count: deleting?.projects ?? 0 })]}
        confirmLabel={t("discovery:tags.deleteConfirm")}
        onConfirm={async () => {
          if (deleting) await remove.mutateAsync(deleting.id);
        }}
      />
    </>
  );
}
