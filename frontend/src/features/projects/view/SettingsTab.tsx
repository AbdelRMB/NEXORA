import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Plus, X } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { ipc, type Project, type ProjectMetadata } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  Badge,
  Button,
  DropdownMenu,
  Field,
  IconButton,
  Input,
  type MenuEntry,
  SegmentedControl,
  Select,
  Textarea,
  toast,
  useErrorMessage,
} from "@/shared/ui";

import { useEditors, useProjectCommands, type UserStatus, useTags } from "../actions/commands";
import { useProjectDialogs } from "../actions/dialogs-store";
import { useCurrentProject } from "./context";

const NO_EDITOR = "default";

function metadataOf(p: Project): ProjectMetadata {
  return {
    displayName: p.displayName,
    description: p.description,
    notes: p.notes,
    editor: p.editor,
    color: p.color,
    icon: p.icon,
  };
}

/** The form of the editable metadata, saved together. */
function MetadataForm({ project }: { project: Project }) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const errorMessage = useErrorMessage();
  const editors = useEditors();
  const [draft, setDraft] = useState<ProjectMetadata>(() => metadataOf(project));
  const save = useMutation({
    mutationFn: () => ipc.projects.update(project.summary.id, draft),
    onSuccess: () => {
      toast.success(t("views:project.settings.saved"));
    },
    onSettled: () => queryClient.invalidateQueries({ queryKey: queryKeys.projects.all }),
  });
  const change = (patch: Partial<ProjectMetadata>) => {
    setDraft((d) => ({ ...d, ...patch }));
  };
  const dirty = JSON.stringify(draft) !== JSON.stringify(metadataOf(project));
  return (
    <form
      className="flex max-w-xl flex-col gap-3"
      onSubmit={(event) => {
        event.preventDefault();
        save.mutate();
      }}
    >
      <Field
        label={t("views:project.settings.name")}
        description={t("views:project.settings.nameDescription", { folder: project.summary.name })}
      >
        {(props) => (
          <Input
            {...props}
            maxLength={120}
            value={draft.displayName}
            placeholder={project.summary.name}
            onChange={(event) => {
              change({ displayName: event.target.value });
            }}
          />
        )}
      </Field>
      <Field label={t("views:project.settings.description")}>
        {(props) => (
          <Textarea
            {...props}
            rows={3}
            maxLength={2000}
            value={draft.description}
            onChange={(event) => {
              change({ description: event.target.value });
            }}
          />
        )}
      </Field>
      <Field
        label={t("views:project.settings.notes")}
        description={t("views:project.settings.notesDescription")}
      >
        {(props) => (
          <Textarea
            {...props}
            rows={3}
            maxLength={2000}
            value={draft.notes}
            onChange={(event) => {
              change({ notes: event.target.value });
            }}
          />
        )}
      </Field>
      <div className="flex gap-4">
        <Field label={t("views:project.settings.editor")}>
          {({ id }) => (
            <Select
              id={id}
              label={t("views:project.settings.editor")}
              value={draft.editor === "" ? NO_EDITOR : draft.editor}
              onValueChange={(v) => {
                change({ editor: v === NO_EDITOR ? "" : v });
              }}
              options={[
                { value: NO_EDITOR, label: t("views:project.settings.editorDefault") },
                ...(editors.data ?? []).map((e) => ({ value: e.id, label: e.name })),
              ]}
              className="w-56"
            />
          )}
        </Field>
        <Field label={t("views:project.settings.color")}>
          {(props) => (
            <Input
              {...props}
              type="color"
              value={draft.color || "#5b5bd6"}
              onChange={(event) => {
                change({ color: event.target.value });
              }}
              className="h-8 w-16 p-1"
            />
          )}
        </Field>
      </div>
      {save.error && (
        <p role="alert" className="text-danger text-sm">
          {errorMessage(save.error)}
        </p>
      )}
      <div className="flex gap-2">
        <Button type="submit" variant="primary" disabled={!dirty} loading={save.isPending}>
          {t("views:project.settings.save")}
        </Button>
        <Button
          variant="ghost"
          disabled={!dirty}
          onClick={() => {
            setDraft(metadataOf(project));
          }}
        >
          {t("views:project.settings.reset")}
        </Button>
      </div>
    </form>
  );
}

/** The tags of the project, with addition and removal. */
function TagsEditor({ project }: { project: Project }) {
  const { t } = useTranslation();
  const tags = useTags();
  const commands = useProjectCommands();
  const dialogs = useProjectDialogs();
  const current = project.summary.tags ?? [];
  const others: MenuEntry[] = (tags.data ?? [])
    .filter((tag) => !current.some((c) => c.id === tag.id))
    .map((tag) => ({
      kind: "item",
      id: tag.id,
      label: tag.name,
      onSelect: () => {
        commands.tag([project.summary], tag.id, true);
      },
    }));
  others.push({
    kind: "item",
    id: "new",
    icon: Plus,
    label: t("projects:tags.new"),
    onSelect: () => {
      dialogs.open("newTag", [project.summary]);
    },
  });
  return (
    <div className="flex flex-wrap items-center gap-1.5">
      {current.map((tag) => (
        <Badge key={tag.id} className="gap-1 pr-0.5">
          {tag.name}
          <IconButton
            size="xs"
            icon={X}
            tooltip={false}
            label={t("views:project.settings.removeTag", { tag: tag.name })}
            onClick={() => {
              commands.tag([project.summary], tag.id, false);
            }}
            className="size-4"
          />
        </Badge>
      ))}
      <DropdownMenu
        trigger={
          <Button size="xs" variant="ghost" icon={Plus}>
            {t("views:project.settings.addTag")}
          </Button>
        }
        items={others}
      />
    </div>
  );
}

/** Settings of the project: metadata, tags, status, removal. */
export function ProjectSettingsTab() {
  const { t } = useTranslation();
  const project = useCurrentProject();
  const commands = useProjectCommands();
  const dialogs = useProjectDialogs();
  const status = project.summary.status;
  const userStatus = status === "archived" || status === "hidden" ? status : "active";
  const present = status !== "missing" && status !== "volume_unavailable";
  return (
    <div className="flex flex-col gap-6 p-4">
      <MetadataForm key={project.summary.id} project={project} />
      <section className="flex flex-col gap-2">
        <h2 className="text-sm font-semibold">{t("views:project.settings.tags")}</h2>
        <TagsEditor project={project} />
      </section>
      <section className="flex flex-col gap-2">
        <h2 className="text-sm font-semibold">{t("views:project.settings.status")}</h2>
        <p className="text-faint text-xs">{t("views:project.settings.statusDescription")}</p>
        {present ? (
          <SegmentedControl
            label={t("views:project.settings.status")}
            value={userStatus}
            onValueChange={(v: UserStatus) => {
              commands.status([project.summary], v);
            }}
            options={(["active", "archived", "hidden"] as const).map((value) => ({
              value,
              label: t(`projects:status.${value}`),
            }))}
          />
        ) : (
          <Badge tone="warning" className="self-start">
            {t(`projects:status.${status}`)}
          </Badge>
        )}
      </section>
      <section className="flex flex-col gap-2">
        <h2 className="text-sm font-semibold">{t("views:project.settings.more")}</h2>
        <p className="text-faint text-xs">{t("views:project.settings.moreSoon")}</p>
      </section>
      <section className="border-border flex flex-col gap-2 border-t pt-4">
        <h2 className="text-sm font-semibold">{t("views:project.settings.removeTitle")}</h2>
        <p className="text-faint text-xs">{t("projects:remove.files")}</p>
        <Button
          variant="secondary"
          className="self-start"
          onClick={() => {
            dialogs.open("remove", [project.summary]);
          }}
        >
          {t("projects:remove.action", { count: 1 })}
        </Button>
      </section>
    </div>
  );
}
