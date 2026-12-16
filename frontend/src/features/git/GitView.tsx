import { useQuery } from "@tanstack/react-query";
import { AlertTriangle, FileDiff, GitBranch, Info } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { useFormat } from "@/shared/i18n/format";
import { toAppError } from "@/shared/lib/errors";
import { ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { EmptyState, ErrorState, Skeleton, Tabs, TabsContent } from "@/shared/ui";

import { BranchesTab } from "./branches/BranchesTab";
import { ChangesPanel } from "./changes/ChangesPanel";
import type { ChangeItem } from "./changes/model";
import { CommitBox, type CommitExtras } from "./commit/CommitBox";
import { ChangeDiff } from "./diff/ChangeDiff";
import { GitHeader } from "./header/GitHeader";
import { HistoryTab } from "./history/HistoryTab";
import { useGitDetails } from "./hooks";
import { LeftChangesBanner, OperationBanner } from "./OperationBanners";
import { StashTab } from "./stash/StashTab";

type Tab = "changes" | "history" | "branches" | "stashes";

function Banner({ tone, children }: { tone: "warning" | "info"; children: React.ReactNode }) {
  const Glyph = tone === "warning" ? AlertTriangle : Info;
  return (
    <p
      role="status"
      className={`border-border flex items-center gap-2 border-b px-3 py-1.5 text-xs ${tone === "warning" ? "bg-warning/10 text-warning" : "bg-info/10 text-info"}`}
    >
      <Glyph aria-hidden className="size-3.5 shrink-0" />
      {children}
    </p>
  );
}

/** The Git tab of a project: header, then changes, history, branches, stashes. */
export function GitView({
  projectId,
  commitExtras,
}: {
  projectId: string;
  commitExtras?: CommitExtras | undefined;
}) {
  const { t } = useTranslation();
  const format = useFormat();
  const [tab, setTab] = useState<Tab>("changes");
  const [active, setActive] = useState<ChangeItem | null>(null);
  const [historyPath, setHistoryPath] = useState("");
  const info = useQuery({ queryKey: queryKeys.git.info(), queryFn: () => ipc.git.info() });
  const details = useGitDetails(projectId);

  if (info.data && !info.data.available) {
    return (
      <EmptyState
        icon={GitBranch}
        title={t(`common:errors.${info.data.errorCode || "GIT_NOT_INSTALLED"}`, {
          minimum: info.data.minimum,
          version: info.data.version,
        })}
        description={t("git:view.installGit")}
        className="h-full"
      />
    );
  }
  if (details.isPending) {
    return (
      <div className="flex flex-col gap-2 p-4">
        <Skeleton className="h-10" />
        <Skeleton className="h-40" />
      </div>
    );
  }
  if (details.isError) {
    return toAppError(details.error).code === "GIT_NOT_A_REPO" ? (
      <EmptyState
        icon={GitBranch}
        title={t("git:view.notARepo")}
        description={t("git:view.notARepoDescription")}
        className="h-full"
      />
    ) : (
      <ErrorState error={details.error} onRetry={() => void details.refetch()} />
    );
  }
  const d = details.data;
  const entries = d.status.entries ?? [];
  const current = active && entries.some((e) => e.path === active.entry.path) ? active : null;
  const side =
    current?.section === "staged"
      ? "staged"
      : current?.section === "untracked"
        ? "untracked"
        : "unstaged";

  return (
    <div className="flex h-full min-h-0 flex-col">
      <GitHeader projectId={projectId} details={d} />
      <OperationBanner projectId={projectId} details={d} />
      {d.status.head.branch !== "" && (
        <LeftChangesBanner projectId={projectId} branch={d.status.head.branch} />
      )}
      {d.large && (
        <Banner tone="info">
          {t("git:view.large", { files: d.trackedFiles, size: format.bytes(d.gitBytes) })}
        </Banner>
      )}
      {d.status.truncated && (
        <Banner tone="info">{t("git:view.truncated", { count: entries.length })}</Banner>
      )}
      <Tabs
        label={t("git:view.sections")}
        value={tab}
        onValueChange={setTab}
        items={[
          { value: "changes", label: t("git:view.changes", { count: entries.length }) },
          { value: "history", label: t("git:view.history") },
          { value: "branches", label: t("git:view.branches") },
          { value: "stashes", label: t("git:view.stashes") },
        ]}
        className="min-h-0 flex-1"
      >
        <TabsContent value="changes" className="min-h-0 flex-1">
          <div className="flex h-full min-h-0">
            <div className="border-border flex w-96 shrink-0 flex-col border-r">
              <ChangesPanel
                projectId={projectId}
                status={d.status}
                active={current}
                onActiveChange={setActive}
                onHistory={(path) => {
                  setHistoryPath(path);
                  setTab("history");
                }}
              />
              <CommitBox projectId={projectId} details={d} extras={commitExtras} />
            </div>
            <div className="min-w-0 flex-1">
              {current ? (
                <ChangeDiff
                  key={current.key}
                  projectId={projectId}
                  path={current.entry.path}
                  side={side}
                />
              ) : (
                <EmptyState icon={FileDiff} title={t("git:view.pickFile")} className="h-full" />
              )}
            </div>
          </div>
        </TabsContent>
        <TabsContent value="history" className="min-h-0 flex-1">
          <HistoryTab
            projectId={projectId}
            path={historyPath}
            onClearPath={() => {
              setHistoryPath("");
            }}
          />
        </TabsContent>
        <TabsContent value="branches" className="min-h-0 flex-1">
          <BranchesTab projectId={projectId} />
        </TabsContent>
        <TabsContent value="stashes" className="min-h-0 flex-1">
          <StashTab projectId={projectId} />
        </TabsContent>
      </Tabs>
    </div>
  );
}
