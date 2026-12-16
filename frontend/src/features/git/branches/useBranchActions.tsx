import { useState } from "react";
import { useTranslation } from "react-i18next";

import { toAppError } from "@/shared/lib/errors";
import { type GitBranch, ipc } from "@/shared/lib/ipc";
import {
  Button,
  Checkbox,
  ConfirmDialog,
  Dialog,
  Field,
  Input,
  Select,
  toast,
  useErrorMessage,
} from "@/shared/ui";

import { useGitDetails, useGitMutation } from "../hooks";
import { CompareDialog } from "./CompareDialog";

type Pending =
  | { kind: "dirty"; branch: GitBranch }
  | { kind: "unmerged"; name: string; commits: number }
  | { kind: "remoteDelete"; name: string }
  | { kind: "create"; start: string }
  | { kind: "rename"; branch: GitBranch }
  | { kind: "leaveBring"; branch: GitBranch }
  | { kind: "merge"; branch: string; squash: boolean }
  | { kind: "rebase"; branch: string }
  | { kind: "compare"; branch: string }
  | null;

/** A valid branch name for the interface (git checks it again). */
export function branchNameError(name: string): boolean {
  return (
    name === "" ||
    name.startsWith("-") ||
    name.startsWith("/") ||
    name.endsWith("/") ||
    name.endsWith(".") ||
    name.endsWith(".lock") ||
    name.includes("..") ||
    name.includes("@{") ||
    /[\s~^:?*[\\]/.test(name) ||
    Array.from({ length: name.length }, (_, i) => name.charCodeAt(i)).some(
      (c) => c < 0x20 || c === 0x7f,
    )
  );
}

/**
 * Branch operations with their dialogs: checkout (stash proposed when
 * local changes are in the way), creation, rename, deletion (a branch with
 * commits found nowhere else needs a danger confirmation), deletion on the
 * remote (separate confirmation).
 */
export function useBranchActions(projectId: string, branches: readonly GitBranch[]) {
  const { t } = useTranslation();
  const errorMessage = useErrorMessage();
  const [pending, setPending] = useState<Pending>(null);
  const [name, setName] = useState("");
  const [checkout, setCheckout] = useState(true);
  const [publish, setPublish] = useState(false);
  const close = () => {
    setPending(null);
  };

  const switchTo = useGitMutation(
    projectId,
    ({ branch, stash }: { branch: GitBranch; stash: boolean }) =>
      ipc.git.switchBranch(projectId, branch.name, branch.remote, stash),
    {
      onSuccess: (_, { branch }) =>
        toast.success(
          t("git:branches.switched", {
            branch: branch.remote ? branch.name.slice(branch.name.indexOf("/") + 1) : branch.name,
          }),
        ),
      onError: (error, { branch }) => {
        if (toAppError(error).code === "GIT_DIRTY") {
          setPending({ kind: "dirty", branch });
          return true;
        }
        return false;
      },
    },
  );
  const remove = useGitMutation(
    projectId,
    ({ name, force }: { name: string; force: boolean }) =>
      ipc.git.deleteBranch(projectId, name, force),
    {
      onSuccess: (_, { name }) => toast.success(t("git:branches.deleted", { branch: name })),
      onError: (error, { name }) => {
        const e = toAppError(error);
        if (e.code === "GIT_BRANCH_NOT_MERGED") {
          setPending({ kind: "unmerged", name, commits: Number(e.params.commits ?? "0") });
          return true;
        }
        return false;
      },
    },
  );
  const removeRemote = useGitMutation(
    projectId,
    (remoteBranch: string) => ipc.git.deleteRemoteBranch(projectId, remoteBranch),
    {
      onSuccess: (_, name) => toast.success(t("git:branches.deleted", { branch: name })),
    },
  );
  const create = useGitMutation(
    projectId,
    (v: { name: string; start: string; checkout: boolean }) =>
      ipc.git.createBranch(projectId, v.name, v.start, v.checkout),
    {
      onSuccess: (_, v) => {
        toast.success(t("git:branches.created", { branch: v.name }));
        close();
      },
      onError: () => true,
    },
  );
  const rename = useGitMutation(
    projectId,
    async (v: { from: string; to: string; publish: boolean }) => {
      await ipc.git.renameBranch(projectId, v.from, v.to);
      if (v.publish)
        await ipc.git.push(projectId, {
          setUpstream: true,
          remote: "origin",
          forceWithLease: false,
          tags: false,
        });
    },
    {
      onSuccess: (_, v) => {
        toast.success(t("git:branches.renamed", { branch: v.to }));
        close();
      },
      onError: () => true,
    },
  );

  const locals = branches.filter((b) => !b.remote);
  const startOptions = [
    { value: "", label: t("git:branches.fromHead") },
    ...branches.map((b) => ({ value: b.name, label: b.name })),
  ];

  const details = useGitDetails(projectId);
  const current = details.data?.status.head.branch ?? "";
  const dirty =
    (details.data?.status.staged ?? 0) +
      (details.data?.status.unstaged ?? 0) +
      (details.data?.status.untracked ?? 0) >
    0;
  const merge = useGitMutation(
    projectId,
    (v: { branch: string; squash: boolean }) => ipc.git.merge(projectId, v.branch, v.squash),
    {
      onSuccess: (_, v) =>
        toast.success(
          v.squash
            ? t("git:branches.squashed", { branch: v.branch })
            : t("git:branches.merged", { branch: v.branch }),
        ),
    },
  );
  const rebase = useGitMutation(projectId, (onto: string) => ipc.git.rebase(projectId, onto), {
    onSuccess: (_, onto) => toast.success(t("git:branches.rebased", { branch: onto })),
  });

  const dialogs = (
    <>
      <Dialog
        open={pending?.kind === "leaveBring"}
        onOpenChange={(open) => {
          if (!open) close();
        }}
        size="sm"
        title={t("git:branches.changesTitle")}
        description={t("git:branches.changesDescription", { branch: current })}
        footer={
          <>
            <Button
              variant="secondary"
              onClick={() => {
                if (pending?.kind === "leaveBring")
                  switchTo.mutate({ branch: pending.branch, stash: true });
                close();
              }}
            >
              {t("git:branches.leave", { branch: current })}
            </Button>
            <Button
              variant="primary"
              onClick={() => {
                if (pending?.kind === "leaveBring")
                  switchTo.mutate({ branch: pending.branch, stash: false });
                close();
              }}
            >
              {t("git:branches.bring")}
            </Button>
          </>
        }
      >
        <p className="text-muted text-sm">{t("git:branches.changesHelp")}</p>
      </Dialog>
      <ConfirmDialog
        open={pending?.kind === "merge"}
        onOpenChange={(open) => {
          if (!open) close();
        }}
        danger={false}
        title={
          pending?.kind === "merge" && pending.squash
            ? t("git:branches.squashTitle", { branch: pending.branch, current })
            : t("git:branches.mergeTitle", {
                branch: pending?.kind === "merge" ? pending.branch : "",
                current,
              })
        }
        consequences={[
          pending?.kind === "merge" && pending.squash
            ? t("git:branches.squashWhat")
            : t("git:branches.mergeWhat"),
        ]}
        confirmLabel={
          pending?.kind === "merge" && pending.squash
            ? t("git:branches.squash")
            : t("git:branches.merge")
        }
        onConfirm={async () => {
          if (pending?.kind === "merge")
            await merge.mutateAsync({ branch: pending.branch, squash: pending.squash });
        }}
      />
      <ConfirmDialog
        open={pending?.kind === "rebase"}
        onOpenChange={(open) => {
          if (!open) close();
        }}
        title={t("git:branches.rebaseTitle", {
          branch: pending?.kind === "rebase" ? pending.branch : "",
          current,
        })}
        consequences={[t("git:branches.rebaseWhat"), t("git:branches.rebasePushed")]}
        confirmLabel={t("git:branches.rebase")}
        onConfirm={async () => {
          if (pending?.kind === "rebase") await rebase.mutateAsync(pending.branch);
        }}
      />
      {pending?.kind === "compare" && (
        <CompareDialog projectId={projectId} base={current} head={pending.branch} onClose={close} />
      )}
      <ConfirmDialog
        open={pending?.kind === "dirty"}
        onOpenChange={(open) => {
          if (!open) close();
        }}
        danger={false}
        title={t("git:branches.dirtyTitle")}
        description={t("git:branches.dirtyDescription")}
        confirmLabel={t("git:branches.stashAndSwitch")}
        onConfirm={async () => {
          if (pending?.kind === "dirty")
            await switchTo.mutateAsync({ branch: pending.branch, stash: true });
        }}
      />
      <ConfirmDialog
        open={pending?.kind === "unmerged"}
        onOpenChange={(open) => {
          if (!open) close();
        }}
        title={t("git:branches.unmergedTitle", {
          branch: pending?.kind === "unmerged" ? pending.name : "",
        })}
        consequences={[
          t("git:branches.unmergedLost", {
            count: pending?.kind === "unmerged" ? pending.commits : 0,
          }),
        ]}
        confirmationText={pending?.kind === "unmerged" ? pending.name : ""}
        confirmLabel={t("git:branches.deleteAnyway")}
        onConfirm={async () => {
          if (pending?.kind === "unmerged")
            await remove.mutateAsync({ name: pending.name, force: true });
        }}
      />
      <ConfirmDialog
        open={pending?.kind === "remoteDelete"}
        onOpenChange={(open) => {
          if (!open) close();
        }}
        title={t("git:branches.remoteDeleteTitle", {
          branch: pending?.kind === "remoteDelete" ? pending.name : "",
        })}
        consequences={[t("git:branches.remoteDeleteEveryone")]}
        confirmationText={pending?.kind === "remoteDelete" ? pending.name : ""}
        confirmLabel={t("git:branches.deleteOnRemote")}
        onConfirm={async () => {
          if (pending?.kind === "remoteDelete") await removeRemote.mutateAsync(pending.name);
        }}
      />
      <Dialog
        open={pending?.kind === "create"}
        onOpenChange={(open) => {
          if (!open) close();
        }}
        size="sm"
        title={t("git:branches.newTitle")}
        footer={
          <Button
            type="submit"
            form="nexora-new-branch"
            variant="primary"
            disabled={branchNameError(name)}
            loading={create.isPending}
          >
            {t("git:branches.create")}
          </Button>
        }
      >
        <form
          id="nexora-new-branch"
          className="flex flex-col gap-3"
          onSubmit={(event) => {
            event.preventDefault();
            if (pending?.kind === "create") create.mutate({ name, start: pending.start, checkout });
          }}
        >
          <Field
            label={t("git:branches.name")}
            {...(name !== "" && branchNameError(name)
              ? { error: t("git:branches.invalidName") }
              : {})}
            {...(create.error ? { error: errorMessage(create.error) } : {})}
          >
            {(props) => (
              <Input
                {...props}
                autoFocus
                maxLength={250}
                value={name}
                onChange={(event) => {
                  setName(event.target.value.replace(/ /g, "-"));
                }}
              />
            )}
          </Field>
          <Field label={t("git:branches.startPoint")}>
            {({ id }) => (
              <Select
                id={id}
                label={t("git:branches.startPoint")}
                value={pending?.kind === "create" ? pending.start : ""}
                onValueChange={(start) => {
                  setPending({ kind: "create", start });
                }}
                options={startOptions}
                className="w-full"
              />
            )}
          </Field>
          <Checkbox
            checked={checkout}
            onCheckedChange={setCheckout}
            label={t("git:branches.switchToIt")}
          />
        </form>
      </Dialog>
      <Dialog
        open={pending?.kind === "rename"}
        onOpenChange={(open) => {
          if (!open) close();
        }}
        size="sm"
        title={t("git:branches.renameTitle", {
          branch: pending?.kind === "rename" ? pending.branch.name : "",
        })}
        footer={
          <Button
            type="submit"
            form="nexora-rename-branch"
            variant="primary"
            disabled={branchNameError(name)}
            loading={rename.isPending}
          >
            {t("git:branches.rename")}
          </Button>
        }
      >
        <form
          id="nexora-rename-branch"
          className="flex flex-col gap-3"
          onSubmit={(event) => {
            event.preventDefault();
            if (pending?.kind === "rename")
              rename.mutate({ from: pending.branch.name, to: name, publish });
          }}
        >
          <Field
            label={t("git:branches.newName")}
            {...(rename.error ? { error: errorMessage(rename.error) } : {})}
          >
            {(props) => (
              <Input
                {...props}
                autoFocus
                maxLength={250}
                value={name}
                onChange={(event) => {
                  setName(event.target.value.replace(/ /g, "-"));
                }}
              />
            )}
          </Field>
          {pending?.kind === "rename" &&
            pending.branch.upstream !== "" &&
            pending.branch.current && (
              <Checkbox
                checked={publish}
                onCheckedChange={setPublish}
                label={t("git:branches.publishRenamed")}
              />
            )}
        </form>
      </Dialog>
    </>
  );

  return {
    dialogs,
    locals,
    /** Checks a branch out; with local changes, asks to leave or bring them. */
    checkout: (branch: GitBranch) => {
      if (dirty) setPending({ kind: "leaveBring", branch });
      else switchTo.mutate({ branch, stash: false });
    },
    current,
    merge: (branch: string, squash: boolean) => {
      setPending({ kind: "merge", branch, squash });
    },
    rebase: (branch: string) => {
      setPending({ kind: "rebase", branch });
    },
    compare: (branch: string) => {
      setPending({ kind: "compare", branch });
    },
    newBranch: (start = "", initialName = "") => {
      setName(initialName);
      setCheckout(true);
      create.reset();
      setPending({ kind: "create", start });
    },
    rename: (branch: GitBranch) => {
      setName(branch.name);
      setPublish(false);
      rename.reset();
      setPending({ kind: "rename", branch });
    },
    remove: (branch: GitBranch) => {
      if (branch.remote) setPending({ kind: "remoteDelete", name: branch.name });
      else remove.mutate({ name: branch.name, force: false });
    },
  };
}
