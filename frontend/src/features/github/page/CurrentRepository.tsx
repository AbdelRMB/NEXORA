import { ArrowDown, ArrowUp, CloudDownload, GitBranch, RefreshCw, Upload } from "lucide-react";
import { useTranslation } from "react-i18next";

import { GitView, useBranchPicker, useGitDetails } from "@/features/git";
import { type GitHubRepo, ipc } from "@/shared/lib/ipc";
import { Button, Combobox, EmptyState, RelativeTime, toast } from "@/shared/ui";

import { GitHubCommitExtras } from "../commit/GitHubCommitExtras";
import { useGitHubMutation } from "../hooks";

type Action = "publish" | "pull" | "push" | "fetch";

/** The one button of GitHub Desktop: what the branch needs next. */
export function primaryAction(upstream: string, ahead: number, behind: number): Action {
  if (upstream === "") return "publish";
  if (behind > 0) return "pull";
  if (ahead > 0) return "push";
  return "fetch";
}

const ICONS = { publish: Upload, pull: CloudDownload, push: Upload, fetch: RefreshCw };

function SmartButton({ projectId }: { projectId: string }) {
  const { t } = useTranslation();
  const details = useGitDetails(projectId);
  const run = useGitHubMutation(
    (action: Action) =>
      action === "fetch"
        ? ipc.git.fetch(projectId)
        : action === "pull"
          ? ipc.git.pull(projectId, false)
          : ipc.git.push(projectId, {
              setUpstream: action === "publish",
              remote: "origin",
              forceWithLease: false,
              tags: false,
            }),
    { onSuccess: (_, action) => toast.success(t(`github:current.done.${action}`)) },
  );
  const s = details.data?.status;
  if (!s) return null;
  const action = primaryAction(s.upstream, s.ahead, s.behind);
  const count = action === "pull" ? s.behind : action === "push" ? s.ahead : 0;
  return (
    <div className="flex items-center gap-3">
      <Button
        variant={action === "fetch" ? "secondary" : "primary"}
        icon={ICONS[action]}
        loading={run.isPending}
        disabled={s.head.detached}
        onClick={() => {
          run.mutate(action);
        }}
      >
        {t(`github:current.actions.${action}`, { count })}
      </Button>
      <span className="text-muted flex flex-col text-xs">
        {s.hasAheadBehind && (
          <span className="flex items-center gap-2">
            <span className="flex items-center gap-0.5">
              <ArrowUp aria-hidden className="size-3" />
              {s.ahead}
            </span>
            <span className="flex items-center gap-0.5">
              <ArrowDown aria-hidden className="size-3" />
              {s.behind}
            </span>
          </span>
        )}
        <span className="text-faint">
          {details.data && details.data.fetchedAt > 0 ? (
            <>
              {t("github:current.lastFetch")} <RelativeTime date={details.data.fetchedAt} />
            </>
          ) : (
            t("github:sync.neverFetched")
          )}
        </span>
      </span>
    </div>
  );
}

/** GitHub Desktop: repository and branch pickers, the action button, then changes, history, branches, stashes. */
export function CurrentRepository({
  repos,
  projectId,
  onProjectChange,
}: {
  repos: readonly GitHubRepo[];
  projectId: string | null;
  onProjectChange: (projectId: string) => void;
}) {
  const { t } = useTranslation();
  const showBranches = useBranchPicker((s) => s.show);
  const current = repos.find((r) => r.projectId === projectId) ?? repos[0];
  if (!current) {
    return <EmptyState icon={GitBranch} title={t("github:current.none")} className="h-full" />;
  }
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-border flex flex-wrap items-center gap-3 border-b px-4 py-2">
        <Combobox
          label={t("github:current.repository")}
          value={current.projectId}
          onValueChange={onProjectChange}
          options={repos.map((r) => ({ value: r.projectId, label: `${r.fullName} — ${r.title}` }))}
          className="w-80"
        />
        <Button
          variant="secondary"
          icon={GitBranch}
          onClick={() => {
            showBranches(current.projectId);
          }}
        >
          {current.detached
            ? t("github:table.detached")
            : current.branch || t("git:header.noBranch")}
        </Button>
        <span className="flex-1" />
        <SmartButton projectId={current.projectId} />
      </div>
      <div className="min-h-0 flex-1">
        <GitView
          key={current.projectId}
          projectId={current.projectId}
          commitExtras={GitHubCommitExtras}
        />
      </div>
    </div>
  );
}
