import { Cherry, GitBranchPlus, MoreHorizontal, Tag, Undo2 } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { type GitCommit, ipc } from "@/shared/lib/ipc";
import {
  Button,
  ConfirmDialog,
  Dialog,
  DropdownMenu,
  Field,
  IconButton,
  Input,
  toast,
  useErrorMessage,
} from "@/shared/ui";

import { branchNameError } from "../branches/useBranchActions";
import { useGitMutation } from "../hooks";

type Pending = "revert" | "cherry" | "branch" | "tag" | null;

/** Cherry-pick, revert, branch or tag from a commit of the history. */
export function CommitActions({ projectId, commit }: { projectId: string; commit: GitCommit }) {
  const { t } = useTranslation();
  const errorMessage = useErrorMessage();
  const [pending, setPending] = useState<Pending>(null);
  const [name, setName] = useState("");
  const [message, setMessage] = useState("");
  const short = commit.hash.slice(0, 7);
  const close = () => {
    setPending(null);
  };
  const cherry = useGitMutation(projectId, () => ipc.git.cherryPick(projectId, commit.hash), {
    onSuccess: () => toast.success(t("git:history.cherryPicked", { hash: short })),
  });
  const revert = useGitMutation(projectId, () => ipc.git.revert(projectId, commit.hash), {
    onSuccess: () => toast.success(t("git:history.reverted", { hash: short })),
  });
  const branch = useGitMutation(
    projectId,
    () => ipc.git.createBranch(projectId, name, commit.hash, true),
    {
      onSuccess: () => {
        toast.success(t("git:branches.created", { branch: name }));
        close();
      },
      onError: () => true,
    },
  );
  const tag = useGitMutation(
    projectId,
    () => ipc.git.createTag(projectId, name, commit.hash, message),
    {
      onSuccess: () => {
        toast.success(t("git:history.tagged", { tag: name }));
        close();
      },
      onError: () => true,
    },
  );
  const ask = (what: Pending) => () => {
    setName("");
    setMessage("");
    branch.reset();
    tag.reset();
    setPending(what);
  };
  return (
    <>
      <DropdownMenu
        align="end"
        trigger={
          <IconButton
            size="xs"
            icon={MoreHorizontal}
            label={t("git:history.actions", { hash: short })}
          />
        }
        items={[
          {
            kind: "item",
            id: "cherry",
            icon: Cherry,
            label: t("git:history.cherryPick"),
            onSelect: ask("cherry"),
          },
          {
            kind: "item",
            id: "revert",
            icon: Undo2,
            label: t("git:history.revert"),
            onSelect: ask("revert"),
          },
          { kind: "separator", id: "s" },
          {
            kind: "item",
            id: "branch",
            icon: GitBranchPlus,
            label: t("git:history.branchHere"),
            onSelect: ask("branch"),
          },
          {
            kind: "item",
            id: "tag",
            icon: Tag,
            label: t("git:history.tagHere"),
            onSelect: ask("tag"),
          },
        ]}
      />
      <ConfirmDialog
        open={pending === "cherry"}
        onOpenChange={(o) => {
          if (!o) close();
        }}
        danger={false}
        title={t("git:history.cherryTitle", { hash: short })}
        consequences={[t("git:history.cherryWhat", { subject: commit.subject })]}
        confirmLabel={t("git:history.cherryPick")}
        onConfirm={async () => {
          await cherry.mutateAsync();
        }}
      />
      <ConfirmDialog
        open={pending === "revert"}
        onOpenChange={(o) => {
          if (!o) close();
        }}
        danger={false}
        title={t("git:history.revertTitle", { hash: short })}
        consequences={[t("git:history.revertWhat", { subject: commit.subject })]}
        confirmLabel={t("git:history.revert")}
        onConfirm={async () => {
          await revert.mutateAsync();
        }}
      />
      <Dialog
        open={pending === "branch" || pending === "tag"}
        onOpenChange={(o) => {
          if (!o) close();
        }}
        size="sm"
        title={
          pending === "tag"
            ? t("git:history.tagTitle", { hash: short })
            : t("git:history.branchTitle", { hash: short })
        }
        footer={
          <Button
            variant="primary"
            disabled={branchNameError(name)}
            loading={branch.isPending || tag.isPending}
            onClick={() => {
              if (pending === "tag") tag.mutate();
              else branch.mutate();
            }}
          >
            {pending === "tag" ? t("git:history.createTag") : t("git:branches.create")}
          </Button>
        }
      >
        <div className="flex flex-col gap-3">
          <Field
            label={t("git:branches.name")}
            {...(branch.error ? { error: errorMessage(branch.error) } : {})}
            {...(tag.error ? { error: errorMessage(tag.error) } : {})}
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
          {pending === "tag" && (
            <Field
              label={t("git:history.tagMessage")}
              description={t("git:history.tagMessageHelp")}
            >
              {(props) => (
                <Input
                  {...props}
                  maxLength={500}
                  value={message}
                  onChange={(event) => {
                    setMessage(event.target.value);
                  }}
                />
              )}
            </Field>
          )}
        </div>
      </Dialog>
    </>
  );
}
