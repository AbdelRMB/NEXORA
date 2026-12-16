import { useNavigate } from "@tanstack/react-router";
import { ExternalLink, GitFork, GitPullRequest, RefreshCw, Star, Upload } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { toAppError } from "@/shared/lib/errors";
import { ipc } from "@/shared/lib/ipc";
import { Badge, Button, ConfirmDialog, EmptyState, ErrorState, Skeleton, toast } from "@/shared/ui";

import { useConnectDialog } from "../auth/ConnectDialog";
import { PublishDialog } from "../dialogs/RepositoryDialogs";
import { useExternalLink } from "../ExternalLink";
import { useGitHubMutation, useGitHubProject, useGitHubStatus } from "../hooks";
import { useGitHubPage } from "../page/GitHubPage";
import { AccessBadge, SyncBadge } from "../sync";

function Row({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="flex items-center gap-3 text-sm">
      <span className="text-muted w-36 shrink-0">{label}</span>
      <span className="min-w-0 flex-1" data-selectable>
        {children}
      </span>
    </div>
  );
}

/** The GitHub tab of a project: what GitHub says of its repository. */
export function ProjectGitHubTab({ projectId, title }: { projectId: string; title: string }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const repo = useGitHubProject(projectId);
  const status = useGitHubStatus();
  const connect = useConnectDialog((s) => s.show);
  const openLink = useExternalLink((s) => s.open);
  const openInSection = useGitHubPage((s) => s.open);
  const [dialog, setDialog] = useState<"publish" | "fork" | "rename" | null>(null);
  const refresh = useGitHubMutation(() => ipc.github.refresh(projectId));
  const fork = useGitHubMutation(() => ipc.github.fork(projectId, ""), {
    onSuccess: () => toast.success(t("github:project.forked")),
  });
  const syncFork = useGitHubMutation(() => ipc.github.syncFork(projectId), {
    onSuccess: () => toast.success(t("github:project.forkSynced")),
  });
  const rename = useGitHubMutation(() => ipc.github.updateRemoteURL(projectId));
  const connected = status.data?.account?.status === "connected";

  if (repo.isPending) return <Skeleton className="m-4 h-32" />;
  if (repo.isError) {
    if (toAppError(repo.error).code !== "NOT_FOUND")
      return <ErrorState error={repo.error} onRetry={() => void repo.refetch()} />;
    return (
      <>
        <EmptyState
          icon={GitPullRequest}
          title={t("github:project.notOnGitHub")}
          description={t("github:project.publishHint")}
          action={
            <Button
              variant="primary"
              icon={Upload}
              disabled={!connected}
              onClick={() => {
                setDialog("publish");
              }}
            >
              {t("github:dialogs.publish")}
            </Button>
          }
          className="h-full"
        />
        {dialog === "publish" && (
          <PublishDialog
            projectId={projectId}
            defaultName={title}
            open
            onOpenChange={() => {
              setDialog(null);
            }}
          />
        )}
      </>
    );
  }
  const r = repo.data;
  return (
    <div className="flex flex-col gap-4 p-4">
      <div className="flex flex-wrap items-center gap-2">
        <h2 className="text-base font-semibold" data-selectable>
          {r.fullName}
        </h2>
        {r.visibility && (
          <Badge>{t(`github:visibility.${r.visibility}`, { defaultValue: r.visibility })}</Badge>
        )}
        {r.fork && <Badge>{t("github:table.fork")}</Badge>}
        <AccessBadge repo={r} />
        <span className="flex-1" />
        <Button
          size="sm"
          variant="secondary"
          icon={GitPullRequest}
          onClick={() => {
            openInSection(projectId);
            void navigate({ to: "/github" });
          }}
        >
          {t("github:project.openSection")}
        </Button>
        <Button
          size="sm"
          variant="ghost"
          icon={ExternalLink}
          onClick={() => {
            openLink(r.htmlUrl || `https://github.com/${r.fullName}`);
          }}
        >
          {t("github:table.openOnGitHub")}
        </Button>
        <Button
          size="sm"
          variant="ghost"
          icon={RefreshCw}
          disabled={!connected}
          loading={refresh.isPending}
          onClick={() => {
            refresh.mutate();
          }}
        >
          {t("github:table.refresh")}
        </Button>
      </div>
      {!connected && (
        <p className="text-info text-sm">
          {t("github:project.connectHint")}{" "}
          <button
            type="button"
            className="text-accent hover:underline"
            onClick={() => {
              connect();
            }}
          >
            {t("github:settings.connect")}
          </button>
        </p>
      )}
      {r.renamedTo !== "" && (
        <p
          role="status"
          className="bg-warning/10 text-warning flex items-center gap-2 rounded-md px-3 py-2 text-sm"
        >
          <span className="flex-1">{t("github:project.renamed", { name: r.renamedTo })}</span>
          <Button
            size="xs"
            variant="secondary"
            onClick={() => {
              setDialog("rename");
            }}
          >
            {t("github:project.updateRemote")}
          </Button>
        </p>
      )}
      <div className="flex flex-col gap-1.5">
        {r.description && <Row label={t("github:project.description")}>{r.description}</Row>}
        <Row label={t("github:project.remote")}>
          <span className="font-mono text-xs">
            {r.remote} · {r.remoteUrl}
          </span>
        </Row>
        <Row label={t("github:project.sync")}>
          <SyncBadge repo={r} withSource />
        </Row>
        <Row label={t("github:project.branch")}>
          {r.branch || t("github:table.detached")} → {r.upstream || t("github:table.noUpstream")}
          {r.defaultBranch && (
            <span className="text-faint ml-2 text-xs">
              {t("github:project.defaultBranch", { branch: r.defaultBranch })}
            </span>
          )}
        </Row>
        {r.parent && <Row label={t("github:project.parent")}>{r.parent}</Row>}
        {r.level === 3 && (
          <Row label={t("github:project.stars")}>
            <span className="flex items-center gap-1">
              <Star aria-hidden className="size-3.5" />
              {r.stars}
            </span>
          </Row>
        )}
        {r.clones > 1 && (
          <Row label={t("github:project.clones")}>
            {t("github:table.clones", { count: r.clones })}
          </Row>
        )}
      </div>
      <div className="flex flex-wrap gap-2">
        {r.level === 3 && !r.canPush && !r.fork && (
          <Button
            size="sm"
            variant="secondary"
            icon={GitFork}
            onClick={() => {
              setDialog("fork");
            }}
          >
            {t("github:project.fork")}
          </Button>
        )}
        {r.fork && (
          <Button
            size="sm"
            variant="secondary"
            icon={RefreshCw}
            loading={syncFork.isPending}
            onClick={() => {
              syncFork.mutate();
            }}
          >
            {t("github:project.syncFork")}
          </Button>
        )}
      </div>
      <p className="text-faint text-xs">{t("github:project.soon")}</p>
      <ConfirmDialog
        open={dialog === "fork"}
        onOpenChange={(open) => {
          if (!open) setDialog(null);
        }}
        danger={false}
        title={t("github:project.forkTitle", { name: r.fullName })}
        consequences={[t("github:project.forkCreates"), t("github:project.forkRemotes")]}
        confirmLabel={t("github:project.fork")}
        onConfirm={async () => {
          await fork.mutateAsync();
        }}
      />
      <ConfirmDialog
        open={dialog === "rename"}
        onOpenChange={(open) => {
          if (!open) setDialog(null);
        }}
        danger={false}
        title={t("github:project.updateRemoteTitle")}
        consequences={[
          t("github:project.updateRemoteWhat", { remote: r.remote, name: r.renamedTo }),
        ]}
        confirmLabel={t("github:project.updateRemote")}
        onConfirm={async () => {
          await rename.mutateAsync();
        }}
      />
    </div>
  );
}
