import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowDown, ArrowUp, Copy, Pencil, Plus, SquareTerminal, Trash2 } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { ipc, type TerminalProfile } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  Badge,
  Button,
  CodeBlock,
  ConfirmDialog,
  Dialog,
  Field,
  IconButton,
  Input,
  Select,
  Textarea,
  useAppErrorHandler,
  useErrorMessage,
} from "@/shared/ui";

import { terminalManager } from "../manager";
import { useShellLabel } from "../shells";

const KINDS = ["general", "frontend", "backend", "tests", "git", "custom"] as const;
const MODES = ["project", "relative", "custom", "home"] as const;
const DEFAULT_SHELL = "@default";

export const EMPTY_PROFILE: TerminalProfile = {
  id: "",
  projectId: "",
  name: "",
  kind: "general",
  shellId: "",
  args: "",
  dirMode: "project",
  dirValue: "",
  env: {},
  startup: "",
  approved: false,
  icon: "",
  color: "",
};

/** "A=1\nB=2" ⇄ { A: "1", B: "2" } */
function envText(env: Readonly<Record<string, string | undefined>> | null): string {
  return Object.entries(env ?? {})
    .map(([k, v]) => `${k}=${v ?? ""}`)
    .join("\n");
}

function parseEnv(text: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const line of text.split(/\r?\n/)) {
    const i = line.indexOf("=");
    if (i > 0) out[line.slice(0, i).trim()] = line.slice(i + 1);
  }
  return out;
}

function useInvalidate() {
  const queryClient = useQueryClient();
  return () => queryClient.invalidateQueries({ queryKey: queryKeys.terminal.all });
}

/** Creates or edits a profile. A changed startup command must be approved again. */
export function ProfileDialog({
  initial,
  onClose,
}: {
  initial: TerminalProfile;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const errorMessage = useErrorMessage();
  const shellLabel = useShellLabel();
  const invalidate = useInvalidate();
  const shells = useQuery({
    queryKey: queryKeys.terminal.shells(),
    queryFn: ipc.terminal.shells,
    staleTime: Infinity,
  });
  const [p, setP] = useState(initial);
  const [env, setEnv] = useState(envText(initial.env));
  const save = useMutation({
    mutationFn: () => ipc.terminal.saveProfile({ ...p, env: parseEnv(env) }),
    onSuccess: () => {
      void invalidate();
      onClose();
    },
  });
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      size="md"
      title={
        initial.id === ""
          ? t("terminal:profiles.newTitle")
          : t("terminal:profiles.editTitle", { name: initial.name })
      }
      footer={
        <Button
          variant="primary"
          disabled={p.name.trim() === ""}
          loading={save.isPending}
          onClick={() => {
            save.mutate();
          }}
        >
          {t("terminal:profiles.save")}
        </Button>
      }
    >
      <div className="flex flex-col gap-3">
        <div className="flex gap-3">
          <Field label={t("terminal:profiles.name")}>
            {(props) => (
              <Input
                {...props}
                maxLength={80}
                value={p.name}
                onChange={(event) => {
                  setP({ ...p, name: event.target.value });
                }}
              />
            )}
          </Field>
          <Field label={t("terminal:profiles.kind")}>
            {({ id }) => (
              <Select
                id={id}
                label={t("terminal:profiles.kind")}
                value={p.kind}
                onValueChange={(kind) => {
                  setP({ ...p, kind });
                }}
                options={KINDS.map((k) => ({ value: k, label: t(`terminal:profiles.kinds.${k}`) }))}
                className="w-36"
              />
            )}
          </Field>
        </div>
        <Field label={t("terminal:profiles.shell")}>
          {({ id }) => (
            <Select
              id={id}
              label={t("terminal:profiles.shell")}
              value={p.shellId === "" ? DEFAULT_SHELL : p.shellId}
              onValueChange={(v) => {
                setP({ ...p, shellId: v === DEFAULT_SHELL ? "" : v });
              }}
              options={[
                { value: DEFAULT_SHELL, label: t("terminal:profiles.defaultShell") },
                ...(shells.data ?? [])
                  .filter((s) => s.errorCode === "")
                  .map((s) => ({ value: s.id, label: shellLabel(s) })),
              ]}
              className="w-full"
            />
          )}
        </Field>
        <Field label={t("terminal:profiles.args")} description={t("terminal:profiles.argsHelp")}>
          {(props) => (
            <Input
              {...props}
              maxLength={1024}
              value={p.args}
              className="font-mono"
              onChange={(event) => {
                setP({ ...p, args: event.target.value });
              }}
            />
          )}
        </Field>
        <div className="flex gap-3">
          <Field label={t("terminal:profiles.dirMode")}>
            {({ id }) => (
              <Select
                id={id}
                label={t("terminal:profiles.dirMode")}
                value={p.dirMode}
                onValueChange={(dirMode) => {
                  setP({ ...p, dirMode });
                }}
                options={MODES.map((m) => ({ value: m, label: t(`terminal:profiles.modes.${m}`) }))}
                className="w-48"
              />
            )}
          </Field>
          {(p.dirMode === "relative" || p.dirMode === "custom") && (
            <Field
              label={
                p.dirMode === "relative"
                  ? t("terminal:profiles.subfolder")
                  : t("terminal:profiles.folder")
              }
            >
              {(props) => (
                <Input
                  {...props}
                  maxLength={1024}
                  value={p.dirValue}
                  className="font-mono"
                  onChange={(event) => {
                    setP({ ...p, dirValue: event.target.value });
                  }}
                />
              )}
            </Field>
          )}
        </div>
        <Field label={t("terminal:profiles.env")} description={t("terminal:profiles.envHelp")}>
          {(props) => (
            <Textarea
              {...props}
              rows={3}
              value={env}
              className="font-mono text-xs"
              onChange={(event) => {
                setEnv(event.target.value);
              }}
            />
          )}
        </Field>
        <Field
          label={t("terminal:profiles.startup")}
          description={t("terminal:profiles.startupHelp")}
        >
          {(props) => (
            <Input
              {...props}
              maxLength={4096}
              value={p.startup}
              className="font-mono"
              onChange={(event) => {
                setP({ ...p, startup: event.target.value });
              }}
            />
          )}
        </Field>
        {save.error && (
          <p role="alert" className="text-danger text-sm">
            {errorMessage(save.error)}
          </p>
        )}
      </div>
    </Dialog>
  );
}

/** Profiles of a project (and global ones): open, edit, order, approve, suggestions. */
export function ProfilesPanel({ projectId }: { projectId: string }) {
  const { t } = useTranslation();
  const onError = useAppErrorHandler();
  const invalidate = useInvalidate();
  const [editing, setEditing] = useState<TerminalProfile | null>(null);
  const [deleting, setDeleting] = useState<TerminalProfile | null>(null);
  const [approving, setApproving] = useState<TerminalProfile | null>(null);
  const profiles = useQuery({
    queryKey: queryKeys.terminal.profiles(projectId),
    queryFn: () => ipc.terminal.profiles(projectId),
  });
  const suggested = useQuery({
    queryKey: queryKeys.terminal.suggestedProfiles(projectId),
    queryFn: () => ipc.terminal.suggestedProfiles(projectId),
  });
  const act = useMutation({
    mutationFn: (fn: () => Promise<unknown>) => fn(),
    onSettled: invalidate,
    onError,
  });
  const list = profiles.data ?? [];
  const mine = list.filter((p) => p.projectId === projectId);
  const names = new Set(list.map((p) => p.name));
  const fresh = (suggested.data ?? []).filter((s) => !names.has(s.name));
  const move = (id: string, step: number) => {
    const ids = mine.map((p) => p.id);
    const i = ids.indexOf(id);
    const j = i + step;
    if (j < 0 || j >= ids.length) return;
    [ids[i], ids[j]] = [ids[j] ?? "", ids[i] ?? ""];
    act.mutate(() => ipc.terminal.reorderProfiles(ids));
  };
  return (
    <div className="flex flex-col gap-4">
      <section className="flex flex-col gap-1.5">
        <header className="flex items-center gap-2">
          <h3 className="flex-1 text-sm font-semibold">{t("terminal:profiles.title")}</h3>
          <Button
            size="xs"
            icon={Plus}
            onClick={() => {
              setEditing({ ...EMPTY_PROFILE, projectId });
            }}
          >
            {t("terminal:profiles.new")}
          </Button>
        </header>
        {list.length === 0 ? (
          <p className="text-faint text-xs">{t("terminal:profiles.none")}</p>
        ) : (
          <ul className="border-border divide-border divide-y rounded-md border">
            {list.map((p) => (
              <li key={p.id} className="flex items-center gap-2 px-2 py-1.5">
                <div className="flex min-w-0 flex-1 flex-col">
                  <span className="flex items-center gap-1.5 text-sm">
                    {p.name}
                    <Badge>{t(`terminal:profiles.kinds.${p.kind}`)}</Badge>
                    {p.projectId === "" && <Badge>{t("terminal:commands.global")}</Badge>}
                  </span>
                  {p.startup !== "" && (
                    <span className="text-faint flex items-center gap-1.5 truncate text-xs">
                      <code className="truncate">{p.startup}</code>
                      {p.approved ? (
                        <Badge tone="success">{t("terminal:profiles.approved")}</Badge>
                      ) : (
                        <button
                          type="button"
                          className="text-accent hover:underline"
                          onClick={() => {
                            setApproving(p);
                          }}
                        >
                          {t("terminal:profiles.approve")}
                        </button>
                      )}
                    </span>
                  )}
                </div>
                <IconButton
                  size="xs"
                  icon={SquareTerminal}
                  label={t("terminal:profiles.open", { name: p.name })}
                  onClick={() => void terminalManager.open({ profileId: p.id, projectId })}
                />
                {p.projectId === projectId && (
                  <>
                    <IconButton
                      size="xs"
                      icon={ArrowUp}
                      label={t("terminal:profiles.up", { name: p.name })}
                      onClick={() => {
                        move(p.id, -1);
                      }}
                    />
                    <IconButton
                      size="xs"
                      icon={ArrowDown}
                      label={t("terminal:profiles.down", { name: p.name })}
                      onClick={() => {
                        move(p.id, 1);
                      }}
                    />
                  </>
                )}
                <IconButton
                  size="xs"
                  icon={Copy}
                  label={t("terminal:profiles.duplicate", { name: p.name })}
                  onClick={() => {
                    act.mutate(() =>
                      ipc.terminal.duplicateProfile(
                        p.id,
                        t("terminal:profiles.copyName", { name: p.name }),
                      ),
                    );
                  }}
                />
                <IconButton
                  size="xs"
                  icon={Pencil}
                  label={t("terminal:profiles.edit", { name: p.name })}
                  onClick={() => {
                    setEditing(p);
                  }}
                />
                <IconButton
                  size="xs"
                  icon={Trash2}
                  label={t("terminal:profiles.delete", { name: p.name })}
                  onClick={() => {
                    setDeleting(p);
                  }}
                />
              </li>
            ))}
          </ul>
        )}
      </section>
      {fresh.length > 0 && (
        <section className="flex flex-col gap-1.5">
          <h3 className="text-sm font-semibold">{t("terminal:profiles.suggestions")}</h3>
          <p className="text-faint text-xs">{t("terminal:profiles.suggestionsHelp")}</p>
          <ul className="flex flex-wrap gap-1.5">
            {fresh.map((s) => (
              <li key={s.name}>
                <Button
                  size="xs"
                  variant="secondary"
                  icon={Plus}
                  onClick={() => {
                    act.mutate(() => ipc.terminal.saveProfile(s));
                  }}
                >
                  {s.name}
                </Button>
              </li>
            ))}
          </ul>
        </section>
      )}
      {editing && (
        <ProfileDialog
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
        title={t("terminal:profiles.deleteTitle", { name: deleting?.name ?? "" })}
        confirmLabel={t("terminal:profiles.deleteConfirm")}
        onConfirm={async () => {
          if (deleting) await act.mutateAsync(() => ipc.terminal.deleteProfile(deleting.id));
        }}
      />
      <ConfirmDialog
        open={approving !== null}
        onOpenChange={(open) => {
          if (!open) setApproving(null);
        }}
        danger={false}
        title={t("terminal:profiles.approveTitle", { name: approving?.name ?? "" })}
        description={t("terminal:profiles.approveDescription")}
        consequences={[
          <CodeBlock key="c" code={approving?.startup ?? ""} language="bash" noCopy />,
        ]}
        confirmLabel={t("terminal:profiles.approve")}
        onConfirm={async () => {
          if (approving) await act.mutateAsync(() => ipc.terminal.approveStartup(approving.id));
        }}
      />
    </div>
  );
}
