import { useQuery } from "@tanstack/react-query";
import { Archive, ArchiveRestore, Trash2 } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { type GitStash, ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  Button,
  Checkbox,
  cn,
  ConfirmDialog,
  Dialog,
  EmptyState,
  ErrorState,
  Field,
  Input,
  RelativeTime,
  Skeleton,
  toast,
} from "@/shared/ui";

import { useDiffPrefs } from "../diff/ChangeDiff";
import { FileDiffView } from "../diff/FileDiffView";
import { useGitMutation } from "../hooks";

/** The git name of an entry: "stash@{0}". */
function stashRef(index: number): string {
  return `stash@{${String(index)}}`;
}

/** Puts the local changes aside (message, untracked files, staged only). */
export function StashDialog({
  projectId,
  open,
  onOpenChange,
}: {
  projectId: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const { t } = useTranslation();
  const [message, setMessage] = useState("");
  const [untracked, setUntracked] = useState(true);
  const [stagedOnly, setStagedOnly] = useState(false);
  const push = useGitMutation(
    projectId,
    () => ipc.git.stashPush(projectId, { message, untracked, stagedOnly }),
    {
      onSuccess: () => {
        toast.success(t("git:stash.saved"));
        setMessage("");
        onOpenChange(false);
      },
    },
  );
  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      size="sm"
      title={t("git:stash.title")}
      description={t("git:stash.description")}
      footer={
        <Button type="submit" form="nexora-stash" variant="primary" loading={push.isPending}>
          {t("git:stash.save")}
        </Button>
      }
    >
      <form
        id="nexora-stash"
        className="flex flex-col gap-3"
        onSubmit={(event) => {
          event.preventDefault();
          push.mutate();
        }}
      >
        <Field label={t("git:stash.message")}>
          {(props) => (
            <Input
              {...props}
              autoFocus
              maxLength={200}
              value={message}
              onChange={(event) => {
                setMessage(event.target.value.replace(/[\r\n]/g, " "));
              }}
            />
          )}
        </Field>
        <Checkbox
          checked={untracked}
          disabled={stagedOnly}
          onCheckedChange={setUntracked}
          label={t("git:stash.untracked")}
        />
        <Checkbox
          checked={stagedOnly}
          onCheckedChange={(on) => {
            setStagedOnly(on);
            if (on) setUntracked(false);
          }}
          label={t("git:stash.stagedOnly")}
        />
      </form>
    </Dialog>
  );
}

function StashContent({ projectId, index }: { projectId: string; index: number }) {
  const mode = useDiffPrefs((s) => s.mode);
  const files = useQuery({
    queryKey: queryKeys.git.stash(projectId, index),
    queryFn: () => ipc.git.stashDiff(projectId, index),
  });
  if (files.isPending) return <Skeleton className="m-3 h-20" />;
  if (files.isError) return <ErrorState error={files.error} onRetry={() => void files.refetch()} />;
  return (
    <div className="flex flex-col gap-3 p-2">
      {files.data.map((f) => (
        <section key={f.path} className="border-border rounded border">
          <h4 className="bg-surface px-2 py-1 font-mono text-xs">{f.path}</h4>
          <FileDiffView file={f} mode={mode} />
        </section>
      ))}
    </div>
  );
}

/** The stash entries: apply, pop, drop (confirmed). */
export function StashTab({ projectId }: { projectId: string }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const [selected, setSelected] = useState(0);
  const [dropping, setDropping] = useState<GitStash | null>(null);
  const stashes = useQuery({
    queryKey: queryKeys.git.stashes(projectId),
    queryFn: () => ipc.git.stashes(projectId),
  });
  const apply = useGitMutation(
    projectId,
    ({ index, pop }: { index: number; pop: boolean }) => ipc.git.stashApply(projectId, index, pop),
    {
      onSuccess: (_, { pop }) =>
        toast.success(pop ? t("git:stash.popped") : t("git:stash.applied")),
    },
  );
  const drop = useGitMutation(projectId, (index: number) => ipc.git.stashDrop(projectId, index), {
    onSuccess: () => {
      setSelected(0);
    },
  });
  const list = stashes.data ?? [];
  const current = list.find((s) => s.index === selected) ?? list[0];
  return (
    <div className="flex h-full min-h-0">
      <div className="border-border flex w-80 shrink-0 flex-col border-r">
        <div className="p-2">
          <Button
            size="sm"
            icon={Archive}
            onClick={() => {
              setOpen(true);
            }}
          >
            {t("git:stash.new")}
          </Button>
        </div>
        {stashes.isPending ? (
          <Skeleton className="m-3 h-8" />
        ) : stashes.isError ? (
          <ErrorState error={stashes.error} onRetry={() => void stashes.refetch()} />
        ) : list.length === 0 ? (
          <EmptyState
            icon={Archive}
            title={t("git:stash.empty")}
            description={t("git:stash.emptyDescription")}
          />
        ) : (
          <ul aria-label={t("git:stash.label")} className="min-h-0 flex-1 overflow-auto">
            {list.map((s) => (
              <li key={s.index}>
                <button
                  type="button"
                  onClick={() => {
                    setSelected(s.index);
                  }}
                  className={cn(
                    "hover:bg-surface-hover flex w-full flex-col px-3 py-1.5 text-left",
                    current?.index === s.index && "bg-accent/15",
                  )}
                >
                  <span className="truncate text-sm">{s.message}</span>
                  <span className="text-faint text-xs">
                    {stashRef(s.index)} · <RelativeTime date={s.date} />
                  </span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>
      <div className="flex min-w-0 flex-1 flex-col">
        {current && (
          <>
            <div className="border-border flex items-center gap-2 border-b px-3 py-1.5">
              <span className="min-w-0 flex-1 truncate text-sm">{current.message}</span>
              <Button
                size="xs"
                variant="primary"
                icon={ArchiveRestore}
                loading={apply.isPending}
                onClick={() => {
                  apply.mutate({ index: current.index, pop: true });
                }}
              >
                {t("git:stash.pop")}
              </Button>
              <Button
                size="xs"
                variant="secondary"
                onClick={() => {
                  apply.mutate({ index: current.index, pop: false });
                }}
              >
                {t("git:stash.apply")}
              </Button>
              <Button
                size="xs"
                variant="ghost"
                icon={Trash2}
                onClick={() => {
                  setDropping(current);
                }}
              >
                {t("git:stash.drop")}
              </Button>
            </div>
            <div className="min-h-0 flex-1 overflow-auto">
              <StashContent key={current.index} projectId={projectId} index={current.index} />
            </div>
          </>
        )}
      </div>
      <StashDialog projectId={projectId} open={open} onOpenChange={setOpen} />
      <ConfirmDialog
        open={dropping !== null}
        onOpenChange={(o) => {
          if (!o) setDropping(null);
        }}
        title={t("git:stash.dropTitle")}
        consequences={[t("git:stash.dropLost", { message: dropping?.message ?? "" })]}
        confirmLabel={t("git:stash.dropConfirm")}
        onConfirm={async () => {
          if (dropping) await drop.mutateAsync(dropping.index);
        }}
      />
    </div>
  );
}
