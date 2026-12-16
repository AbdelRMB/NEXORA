import {
  ArrowDown,
  ArrowUp,
  ChevronDown,
  CloudDownload,
  GitBranch,
  RefreshCw,
  Upload,
} from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { useFormat } from "@/shared/i18n/format";
import { toAppError } from "@/shared/lib/errors";
import { type GitDetails, ipc } from "@/shared/lib/ipc";
import { Button, ConfirmDialog, DropdownMenu, IconButton, RelativeTime, toast } from "@/shared/ui";

import { useBranchPicker } from "../branches/BranchPicker";
import { useGitMutation } from "../hooks";

type Dialog =
  { kind: "publish" } | { kind: "rejected" } | { kind: "force" } | { kind: "dirtyPull" } | null;

/**
 * Branch (opens the branch picker), upstream, ahead and behind with the
 * time of the last fetch, last commit, and Fetch, Pull, Push.
 */
export function GitHeader({ projectId, details }: { projectId: string; details: GitDetails }) {
  const { t } = useTranslation();
  const format = useFormat();
  const [dialog, setDialog] = useState<Dialog>(null);
  const status = details.status;
  const branch = status.head.branch;
  const dirty = status.staged + status.unstaged > 0;
  const remote = details.remotes?.[0]?.name ?? "";

  const fetch = useGitMutation(projectId, () => ipc.git.fetch(projectId), {
    onSuccess: () => toast.success(t("git:header.fetched")),
  });
  const pull = useGitMutation(
    projectId,
    (autostash: boolean) => ipc.git.pull(projectId, autostash),
    {
      onSuccess: () => toast.success(t("git:header.pulled")),
      onError: (error) => {
        const code = toAppError(error).code;
        if (code === "GIT_DIRTY") {
          setDialog({ kind: "dirtyPull" });
          return true;
        }
        return false;
      },
    },
  );
  const push = useGitMutation(
    projectId,
    (req: { setUpstream?: boolean; forceWithLease?: boolean; tags?: boolean }) =>
      ipc.git.push(projectId, {
        setUpstream: req.setUpstream ?? false,
        remote,
        forceWithLease: req.forceWithLease ?? false,
        tags: req.tags ?? false,
      }),
    {
      onSuccess: () => toast.success(t("git:header.pushed", { branch })),
      onError: (error) => {
        const code = toAppError(error).code;
        if (code === "GIT_NO_UPSTREAM") {
          setDialog({ kind: "publish" });
          return true;
        }
        if (code === "GIT_NON_FAST_FORWARD") {
          setDialog({ kind: "rejected" });
          return true;
        }
        return false;
      },
    },
  );
  const openPicker = useBranchPicker((s) => s.show);
  const busy = fetch.isPending || pull.isPending || push.isPending;

  const startPull = () => {
    if (dirty) setDialog({ kind: "dirtyPull" });
    else pull.mutate(false);
  };
  const startPush = () => {
    if (status.upstream === "" && remote !== "") setDialog({ kind: "publish" });
    else push.mutate({});
  };

  return (
    <div className="border-border flex flex-wrap items-center gap-x-3 gap-y-1 border-b px-3 py-2">
      <Button
        size="sm"
        variant="secondary"
        icon={GitBranch}
        onClick={() => {
          openPicker(projectId);
        }}
        title={t("git:header.switchBranch")}
      >
        <span className="max-w-48 truncate" data-selectable>
          {status.head.detached ? t("git:header.detached") : branch || t("git:header.noBranch")}
        </span>
        <ChevronDown aria-hidden className="size-3.5 opacity-60" />
      </Button>
      <div className="text-muted flex min-w-0 flex-col text-xs">
        <span className="truncate" data-selectable>
          {status.upstream === ""
            ? remote === ""
              ? t("git:header.noRemote")
              : t("git:header.notPublished")
            : t("git:header.tracking", { upstream: status.upstream })}
          {status.hasAheadBehind && (
            <>
              {" · "}
              <span
                className="inline-flex items-center gap-0.5"
                title={t("git:header.aheadTitle", { count: status.ahead })}
              >
                <ArrowUp aria-hidden className="size-3" />
                {status.ahead}
              </span>{" "}
              <span
                className="inline-flex items-center gap-0.5"
                title={t("git:header.behindTitle", { count: status.behind })}
              >
                <ArrowDown aria-hidden className="size-3" />
                {status.behind}
              </span>
            </>
          )}
        </span>
        <span className="text-faint truncate">
          {details.fetchedAt > 0
            ? t("git:header.fetchedAt", { when: format.relative(details.fetchedAt) })
            : t("git:header.neverFetched")}
          {details.lastCommit && (
            <>
              {" · "}
              {t("git:header.lastCommit", { author: details.lastCommit.authorName })}{" "}
              <RelativeTime date={details.lastCommit.authorTime} />
            </>
          )}
        </span>
      </div>
      <span className="flex-1" />
      <Button
        size="sm"
        variant="ghost"
        icon={RefreshCw}
        disabled={busy || remote === ""}
        loading={fetch.isPending}
        onClick={() => {
          fetch.mutate();
        }}
      >
        {t("git:header.fetch")}
      </Button>
      <Button
        size="sm"
        variant="ghost"
        icon={CloudDownload}
        disabled={busy || status.upstream === ""}
        loading={pull.isPending}
        onClick={startPull}
      >
        {t("git:header.pull")}
        {status.behind > 0 && (
          <span className="bg-accent/20 rounded px-1 text-xs">{status.behind}</span>
        )}
      </Button>
      <div className="flex">
        <Button
          size="sm"
          variant={status.ahead > 0 || status.upstream === "" ? "primary" : "ghost"}
          icon={Upload}
          disabled={busy || remote === "" || status.head.detached}
          loading={push.isPending}
          onClick={startPush}
        >
          {status.upstream === "" ? t("git:header.publish") : t("git:header.push")}
          {status.ahead > 0 && (
            <span className="rounded bg-white/20 px-1 text-xs">{status.ahead}</span>
          )}
        </Button>
        <DropdownMenu
          align="end"
          trigger={
            <IconButton
              size="sm"
              icon={ChevronDown}
              label={t("git:header.pushOptions")}
              disabled={busy || remote === ""}
            />
          }
          items={[
            {
              kind: "item",
              id: "tags",
              label: t("git:header.pushTags"),
              disabled: status.upstream === "",
              onSelect: () => {
                push.mutate({ tags: true });
              },
            },
            { kind: "separator", id: "sep" },
            {
              kind: "item",
              id: "force",
              danger: true,
              label: t("git:header.forcePush"),
              disabled: status.upstream === "",
              onSelect: () => {
                setDialog({ kind: "force" });
              },
            },
          ]}
        />
      </div>

      <ConfirmDialog
        open={dialog?.kind === "publish"}
        onOpenChange={(open) => {
          if (!open) setDialog(null);
        }}
        danger={false}
        title={t("git:push.publishTitle", { branch })}
        description={t("git:push.publishDescription", { remote, branch })}
        confirmLabel={t("git:push.publish")}
        onConfirm={async () => {
          await push.mutateAsync({ setUpstream: true });
        }}
      />
      <ConfirmDialog
        open={dialog?.kind === "rejected"}
        onOpenChange={(open) => {
          if (!open) setDialog(null);
        }}
        danger={false}
        title={t("git:push.rejectedTitle")}
        description={t("git:push.rejectedDescription", { upstream: status.upstream })}
        confirmLabel={t("git:push.pullThenPush")}
        onConfirm={async () => {
          await pull.mutateAsync(false);
          await push.mutateAsync({});
        }}
      />
      <ConfirmDialog
        open={dialog?.kind === "force"}
        onOpenChange={(open) => {
          if (!open) setDialog(null);
        }}
        title={t("git:push.forceTitle", { branch })}
        consequences={[
          t("git:push.forceLease", { upstream: status.upstream }),
          t("git:push.forceLost"),
        ]}
        confirmationText={branch}
        confirmLabel={t("git:push.forceConfirm")}
        onConfirm={async () => {
          await push.mutateAsync({ forceWithLease: true });
        }}
      />
      <ConfirmDialog
        open={dialog?.kind === "dirtyPull"}
        onOpenChange={(open) => {
          if (!open) setDialog(null);
        }}
        danger={false}
        title={t("git:pull.dirtyTitle")}
        description={t("git:pull.dirtyDescription")}
        confirmLabel={t("git:pull.autostash")}
        onConfirm={async () => {
          await pull.mutateAsync(true);
        }}
      />
    </div>
  );
}
