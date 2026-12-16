import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Pencil, Play, Plus, Star, Trash2 } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { ipc, type TerminalCommand, type TerminalSuggestion } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  Badge,
  Button,
  Checkbox,
  ConfirmDialog,
  Dialog,
  Field,
  IconButton,
  Input,
  RelativeTime,
  useAppErrorHandler,
  useErrorMessage,
} from "@/shared/ui";

import { requestRun } from "../commands";

const EMPTY: TerminalCommand = {
  id: "",
  projectId: "",
  name: "",
  command: "",
  dir: "",
  profileId: "",
  favorite: false,
  button: true,
  approved: false,
  runCount: 0,
  lastRunAt: 0,
};

function useInvalidate() {
  const queryClient = useQueryClient();
  return () => queryClient.invalidateQueries({ queryKey: queryKeys.terminal.all });
}

/** Creates or edits a saved command. A changed text is approved again. */
export function CommandDialog({
  initial,
  onClose,
}: {
  initial: TerminalCommand;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const errorMessage = useErrorMessage();
  const invalidate = useInvalidate();
  const [c, setC] = useState(initial);
  const save = useMutation({
    mutationFn: () => ipc.terminal.saveCommand(c),
    onSuccess: () => {
      void invalidate();
      onClose();
    },
  });
  const field = (key: "name" | "command" | "dir", label: string, help?: string) => (
    <Field label={label} {...(help ? { description: help } : {})}>
      {(props) => (
        <Input
          {...props}
          value={c[key]}
          maxLength={key === "command" ? 4096 : 200}
          className={key === "command" ? "font-mono" : undefined}
          onChange={(event) => {
            setC({ ...c, [key]: event.target.value });
          }}
        />
      )}
    </Field>
  );
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      size="md"
      title={
        initial.id === ""
          ? t("terminal:commands.newTitle")
          : t("terminal:commands.editTitle", { name: initial.name })
      }
      footer={
        <Button
          variant="primary"
          disabled={c.name.trim() === "" || c.command.trim() === ""}
          loading={save.isPending}
          onClick={() => {
            save.mutate();
          }}
        >
          {t("terminal:commands.save")}
        </Button>
      }
    >
      <div className="flex flex-col gap-3">
        {field("name", t("terminal:commands.name"))}
        {field(
          "command",
          t("terminal:commands.command"),
          initial.approved ? t("terminal:commands.reapprove") : undefined,
        )}
        {c.projectId !== "" &&
          field("dir", t("terminal:commands.dir"), t("terminal:commands.dirHelp"))}
        <Checkbox
          checked={c.button}
          onCheckedChange={(on) => {
            setC({ ...c, button: on });
          }}
          label={t("terminal:commands.button")}
        />
        <Checkbox
          checked={c.favorite}
          onCheckedChange={(on) => {
            setC({ ...c, favorite: on });
          }}
          label={t("terminal:commands.favorite")}
        />
        {save.error && (
          <p role="alert" className="text-danger text-sm">
            {errorMessage(save.error)}
          </p>
        )}
      </div>
    </Dialog>
  );
}

/** Buttons of the saved commands marked as launch buttons. */
export function LaunchButtons({ projectId }: { projectId: string }) {
  const { t } = useTranslation();
  const onError = useAppErrorHandler();
  const commands = useQuery({
    queryKey: queryKeys.terminal.commands(projectId),
    queryFn: () => ipc.terminal.commands(projectId),
  });
  const buttons = (commands.data ?? []).filter((c) => c.button);
  if (buttons.length === 0) return null;
  return (
    <div
      role="toolbar"
      aria-label={t("terminal:commands.launchers")}
      className="flex flex-wrap gap-1.5"
    >
      {buttons.map((c) => (
        <Button
          key={c.id}
          size="xs"
          variant="secondary"
          icon={Play}
          title={c.command}
          onClick={() => {
            requestRun({ kind: "saved", command: c, projectId, target: "new" }).catch(onError);
          }}
        >
          {c.name}
        </Button>
      ))}
    </div>
  );
}

/** Saved commands of a project (and global ones), suggestions and history. */
export function CommandsPanel({ projectId }: { projectId: string }) {
  const { t } = useTranslation();
  const onError = useAppErrorHandler();
  const invalidate = useInvalidate();
  const [editing, setEditing] = useState<TerminalCommand | null>(null);
  const [deleting, setDeleting] = useState<TerminalCommand | null>(null);
  const commands = useQuery({
    queryKey: queryKeys.terminal.commands(projectId),
    queryFn: () => ipc.terminal.commands(projectId),
  });
  const suggestions = useQuery({
    queryKey: queryKeys.terminal.suggestedCommands(projectId),
    queryFn: () => ipc.terminal.suggestedCommands(projectId),
  });
  const history = useQuery({
    queryKey: queryKeys.terminal.history(projectId),
    queryFn: () => ipc.terminal.history(projectId, 20),
  });
  const remove = useMutation({
    mutationFn: (id: string) => ipc.terminal.deleteCommand(id),
    onSettled: invalidate,
    onError,
  });
  const list = commands.data ?? [];
  const saved = new Set(list.map((c) => c.command + "\u0000" + c.dir));
  const fresh = (suggestions.data ?? []).filter((s) => !saved.has(s.command + "\u0000" + s.dir));
  const save = (s: TerminalSuggestion) => {
    setEditing({ ...EMPTY, projectId, name: s.name, command: s.command, dir: s.dir });
  };
  return (
    <div className="flex flex-col gap-4">
      <section className="flex flex-col gap-1.5">
        <header className="flex items-center gap-2">
          <h3 className="flex-1 text-sm font-semibold">{t("terminal:commands.title")}</h3>
          <Button
            size="xs"
            icon={Plus}
            onClick={() => {
              setEditing({ ...EMPTY, projectId });
            }}
          >
            {t("terminal:commands.new")}
          </Button>
        </header>
        {list.length === 0 ? (
          <p className="text-faint text-xs">{t("terminal:commands.none")}</p>
        ) : (
          <ul className="border-border divide-border divide-y rounded-md border">
            {list.map((c) => (
              <li key={c.id} className="flex items-center gap-2 px-2 py-1.5">
                {c.favorite && (
                  <Star
                    aria-label={t("terminal:commands.favorite")}
                    className="text-warning size-3.5"
                  />
                )}
                <div className="flex min-w-0 flex-1 flex-col">
                  <span className="flex items-center gap-1.5 text-sm">
                    {c.name}
                    {c.projectId === "" && <Badge>{t("terminal:commands.global")}</Badge>}
                    {c.approved && <Badge tone="success">{t("terminal:commands.approved")}</Badge>}
                  </span>
                  <code className="text-faint truncate text-xs" title={c.command}>
                    {c.command}
                  </code>
                </div>
                {c.lastRunAt > 0 && (
                  <span className="text-faint text-xs">
                    <RelativeTime date={c.lastRunAt} />
                  </span>
                )}
                <IconButton
                  size="xs"
                  icon={Play}
                  label={t("terminal:commands.run", { name: c.name })}
                  onClick={() => {
                    requestRun({ kind: "saved", command: c, projectId, target: "new" }).catch(
                      onError,
                    );
                  }}
                />
                <IconButton
                  size="xs"
                  icon={Pencil}
                  label={t("terminal:commands.edit", { name: c.name })}
                  onClick={() => {
                    setEditing(c);
                  }}
                />
                <IconButton
                  size="xs"
                  icon={Trash2}
                  label={t("terminal:commands.delete", { name: c.name })}
                  onClick={() => {
                    setDeleting(c);
                  }}
                />
              </li>
            ))}
          </ul>
        )}
      </section>
      {fresh.length > 0 && (
        <section className="flex flex-col gap-1.5">
          <h3 className="text-sm font-semibold">{t("terminal:commands.suggestions")}</h3>
          <p className="text-faint text-xs">{t("terminal:commands.suggestionsHelp")}</p>
          <ul className="flex flex-col gap-1">
            {fresh.map((s) => (
              <li key={s.command + s.dir} className="flex items-center gap-2 text-sm">
                <code className="min-w-0 flex-1 truncate text-xs">{s.command}</code>
                {s.dir !== "" && <span className="text-faint text-xs">{s.dir}</span>}
                <Badge>{s.source}</Badge>
                <IconButton
                  size="xs"
                  icon={Play}
                  label={t("terminal:commands.run", { name: s.name })}
                  onClick={() => {
                    requestRun({
                      kind: "suggestion",
                      suggestion: s,
                      projectId,
                      target: "new",
                    }).catch(onError);
                  }}
                />
                <IconButton
                  size="xs"
                  icon={Plus}
                  label={t("terminal:commands.saveSuggestion", { name: s.name })}
                  onClick={() => {
                    save(s);
                  }}
                />
              </li>
            ))}
          </ul>
        </section>
      )}
      <section className="flex flex-col gap-1.5">
        <h3 className="text-sm font-semibold">{t("terminal:history.title")}</h3>
        {(history.data ?? []).length === 0 ? (
          <p className="text-faint text-xs">{t("terminal:history.none")}</p>
        ) : (
          <ul className="flex flex-col gap-0.5 text-xs">
            {(history.data ?? []).map((h) => (
              <li key={h.id} className="flex items-center gap-2">
                <code className="min-w-0 flex-1 truncate">{h.command}</code>
                <span
                  className={
                    h.hasExitCode
                      ? h.exitCode === 0
                        ? "text-success"
                        : "text-danger"
                      : "text-faint"
                  }
                >
                  {h.hasExitCode
                    ? t("terminal:history.exit", { code: h.exitCode })
                    : t("terminal:history.typed")}
                </span>
                <span className="text-faint">
                  <RelativeTime date={h.ranAt} />
                </span>
              </li>
            ))}
          </ul>
        )}
      </section>
      {editing && (
        <CommandDialog
          initial={editing}
          onClose={() => {
            setEditing(null);
          }}
        />
      )}
      <ConfirmDialog
        open={deleting !== null}
        onOpenChange={(open) => {
          if (!open) setDeleting(null);
        }}
        title={t("terminal:commands.deleteTitle", { name: deleting?.name ?? "" })}
        confirmLabel={t("terminal:commands.deleteConfirm")}
        onConfirm={async () => {
          if (deleting) await remove.mutateAsync(deleting.id);
        }}
      />
    </div>
  );
}
