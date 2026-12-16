import { useQuery } from "@tanstack/react-query";
import { AlertTriangle, GitCommitHorizontal } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { useFormat } from "@/shared/i18n/format";
import { type GitDetails, type GitWarning, ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  Button,
  Checkbox,
  cn,
  CodeBlock,
  ConfirmDialog,
  Input,
  KbdSequence,
  Textarea,
  toast,
} from "@/shared/ui";

import { commitMessage, useCommitDrafts } from "../drafts";
import { gitOutput, useGitMutation } from "../hooks";
import { IdentityDialog } from "./IdentityDialog";

/** Conventional length of a commit title, and the hard limit shown. */
export const TITLE_SOFT = 50;
export const TITLE_MAX = 72;

const EMPTY = { title: "", body: "" };

/**
 * The commit form: title (50/72 counter), description, author, amend, and
 * "Commit to <branch>" (Ctrl+Enter). The draft is kept per project. A
 * commit on a protected branch, or with likely secrets or large files
 * staged, asks for a confirmation.
 */
/** Extra controls of the commit form (GitHub co-authors and attribution). */
export type CommitExtras = React.ComponentType<{
  projectId: string;
  identityEmail: string;
  /** Lines added at the end of the message (trailers). */
  onTrailers: (lines: string[]) => void;
}>;

export function CommitBox({
  projectId,
  details,
  extras: Extras,
}: {
  projectId: string;
  details: GitDetails;
  extras?: CommitExtras | undefined;
}) {
  const { t } = useTranslation();
  const format = useFormat();
  const draft = useCommitDrafts((s) => s.drafts[projectId] ?? EMPTY);
  const setDraft = useCommitDrafts((s) => s.setDraft);
  const clearDraft = useCommitDrafts((s) => s.clearDraft);
  const [amend, setAmend] = useState(false);
  const [identityOpen, setIdentityOpen] = useState(false);
  const [confirm, setConfirm] = useState<{
    protectedBranch: boolean;
    warnings: GitWarning[];
  } | null>(null);
  const status = details.status;
  const branch = status.head.branch || t("git:header.detached");
  const warnings = useQuery({
    queryKey: [...queryKeys.git.warnings(projectId), status.staged],
    queryFn: () => ipc.git.commitWarnings(projectId),
    enabled: status.staged > 0,
  });
  const [output, setOutput] = useState("");
  const [trailers, setTrailers] = useState<string[]>([]);
  const [undoing, setUndoing] = useState(false);
  const message = () => {
    const base = commitMessage(draft);
    return trailers.length === 0 ? base : `${base}\n\n${trailers.join("\n")}`;
  };
  const undo = useGitMutation(projectId, () => ipc.git.undoCommit(projectId), {
    onSuccess: () => toast.success(t("git:commit.undone")),
  });
  const commit = useGitMutation(projectId, () => ipc.git.commit(projectId, message(), amend), {
    onError: (error) => {
      // Hooks (pre-commit, commit-msg) explain why they refused.
      setOutput(gitOutput(error));
      return false;
    },
    onSuccess: () => {
      setOutput("");
      clearDraft(projectId);
      setAmend(false);
      toast.success(t("git:commit.done", { branch }));
    },
  });
  const noIdentity = details.identityName === "" || details.identityEmail === "";
  const title = draft.title;
  const canCommit =
    title.trim() !== "" &&
    !noIdentity &&
    (status.staged > 0 || amend) &&
    status.conflicts === 0 &&
    !commit.isPending;

  const submit = () => {
    if (!canCommit) return;
    const list = status.staged > 0 ? (warnings.data ?? []) : [];
    if (details.protected || list.length > 0) {
      setConfirm({ protectedBranch: details.protected, warnings: list });
      return;
    }
    commit.mutate();
  };

  return (
    <form
      aria-label={t("git:commit.label")}
      className="border-border flex flex-col gap-2 border-t p-2"
      onSubmit={(event) => {
        event.preventDefault();
        submit();
      }}
      onKeyDown={(event) => {
        if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
          event.preventDefault();
          submit();
        }
      }}
    >
      <div className="relative">
        <Input
          aria-label={t("git:commit.title")}
          placeholder={t("git:commit.titlePlaceholder")}
          value={title}
          maxLength={500}
          onChange={(event) => {
            setDraft(projectId, { ...draft, title: event.target.value.replace(/\n/g, " ") });
          }}
          className="pr-14"
        />
        <span
          aria-live="polite"
          className={cn(
            "absolute top-1/2 right-2 -translate-y-1/2 text-xs tabular-nums",
            title.length > TITLE_MAX
              ? "text-danger"
              : title.length > TITLE_SOFT
                ? "text-warning"
                : "text-faint",
          )}
          title={t("git:commit.counter", { soft: TITLE_SOFT, max: TITLE_MAX })}
        >
          {title.length}/{title.length > TITLE_SOFT ? TITLE_MAX : TITLE_SOFT}
        </span>
      </div>
      <Textarea
        aria-label={t("git:commit.description")}
        placeholder={t("git:commit.descriptionPlaceholder")}
        rows={3}
        value={draft.body}
        maxLength={60_000}
        onChange={(event) => {
          setDraft(projectId, { ...draft, body: event.target.value });
        }}
      />
      {Extras && (
        <Extras
          projectId={projectId}
          identityEmail={details.identityEmail}
          onTrailers={setTrailers}
        />
      )}
      <Checkbox
        checked={amend}
        disabled={details.lastCommit === null}
        onCheckedChange={(on) => {
          setAmend(on);
          if (on && title.trim() === "" && details.lastCommit) {
            setDraft(projectId, { title: details.lastCommit.subject, body: draft.body });
          }
        }}
        label={t("git:commit.amend")}
      />
      {noIdentity ? (
        <p className="text-warning flex items-start gap-1.5 text-xs">
          <AlertTriangle aria-hidden className="mt-0.5 size-3.5 shrink-0" />
          <span>
            {t("git:commit.noIdentity")}{" "}
            <button
              type="button"
              className="text-accent hover:underline"
              onClick={() => {
                setIdentityOpen(true);
              }}
            >
              {t("git:commit.setIdentity")}
            </button>
          </span>
        </p>
      ) : (
        <p className="text-faint truncate text-xs" data-selectable>
          {t("git:commit.author", { name: details.identityName, email: details.identityEmail })}{" "}
          <button
            type="button"
            className="text-accent hover:underline"
            onClick={() => {
              setIdentityOpen(true);
            }}
          >
            {t("git:commit.change")}
          </button>
        </p>
      )}
      {(warnings.data ?? []).length > 0 && status.staged > 0 && (
        <ul className="text-warning flex flex-col gap-0.5 text-xs">
          {(warnings.data ?? []).map((w) => (
            <li key={w.path} className="flex items-center gap-1.5">
              <AlertTriangle aria-hidden className="size-3.5 shrink-0" />
              <span className="truncate">
                {w.reason === "secret"
                  ? t("git:commit.warnSecret", { path: w.path })
                  : t("git:commit.warnLarge", { path: w.path, size: format.bytes(w.size) })}
              </span>
            </li>
          ))}
        </ul>
      )}
      {status.conflicts > 0 && <p className="text-danger text-xs">{t("git:commit.conflicts")}</p>}
      {output !== "" && (
        <div className="flex flex-col gap-1">
          <p className="text-danger text-xs">{t("git:commit.failedOutput")}</p>
          <CodeBlock code={output} className="max-h-40 overflow-auto" />
        </div>
      )}
      <Button
        type="submit"
        variant="primary"
        icon={GitCommitHorizontal}
        disabled={!canCommit}
        loading={commit.isPending}
      >
        {amend ? t("git:commit.amendButton", { branch }) : t("git:commit.button", { branch })}
        <KbdSequence keys="Mod+Enter" className="ml-auto opacity-70" />
      </Button>
      {details.lastCommit && (status.upstream === "" || status.ahead > 0) && (
        <p className="text-faint flex items-center gap-1 truncate text-xs">
          <span className="truncate">
            {t("git:commit.lastUnpushed", { subject: details.lastCommit.subject })}
          </span>
          <button
            type="button"
            className="text-accent shrink-0 hover:underline"
            onClick={() => {
              setUndoing(true);
            }}
          >
            {t("git:commit.undo")}
          </button>
        </p>
      )}
      <ConfirmDialog
        open={undoing}
        onOpenChange={setUndoing}
        danger={false}
        title={t("git:commit.undoTitle")}
        consequences={[t("git:commit.undoWhat", { subject: details.lastCommit?.subject ?? "" })]}
        confirmLabel={t("git:commit.undo")}
        onConfirm={async () => {
          await undo.mutateAsync();
        }}
      />
      <ConfirmDialog
        open={confirm !== null}
        onOpenChange={(open) => {
          if (!open) setConfirm(null);
        }}
        danger={false}
        title={t("git:commit.confirmTitle")}
        consequences={[
          ...(confirm?.protectedBranch ? [t("git:commit.protected", { branch })] : []),
          ...(confirm?.warnings ?? []).map((w) =>
            w.reason === "secret"
              ? t("git:commit.warnSecret", { path: w.path })
              : t("git:commit.warnLarge", { path: w.path, size: format.bytes(w.size) }),
          ),
        ]}
        confirmLabel={t("git:commit.confirm")}
        onConfirm={async () => {
          await commit.mutateAsync();
        }}
      />
      {identityOpen && (
        <IdentityDialog
          projectId={projectId}
          open
          onOpenChange={setIdentityOpen}
          name={details.identityName}
          email={details.identityEmail}
        />
      )}
    </form>
  );
}
