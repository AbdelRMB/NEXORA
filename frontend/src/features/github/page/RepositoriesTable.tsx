import { useNavigate } from "@tanstack/react-router";
import { ExternalLink, FolderGit2, GitPullRequest, MoreHorizontal, RefreshCw } from "lucide-react";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { type GitHubRepo, ipc } from "@/shared/lib/ipc";
import {
  Badge,
  Button,
  type Column,
  DataList,
  DropdownMenu,
  EmptyState,
  IconButton,
  type MenuEntry,
  RelativeTime,
  SearchInput,
  Select,
  toast,
} from "@/shared/ui";

import { useConnectDialog } from "../auth/ConnectDialog";
import { useExternalLink } from "../ExternalLink";
import { useGitHubMutation, useGitHubRepositories, useGitHubStatus } from "../hooks";
import { AccessBadge, SyncBadge } from "../sync";

export type RepoFilter =
  | "all"
  | "synced"
  | "ahead"
  | "behind"
  | "diverged"
  | "changes"
  | "private"
  | "public"
  | "unavailable"
  | "clones"
  | "archived"
  | "forks";

export const REPO_FILTERS: readonly RepoFilter[] = [
  "all",
  "synced",
  "ahead",
  "behind",
  "diverged",
  "changes",
  "private",
  "public",
  "unavailable",
  "clones",
  "archived",
  "forks",
];

type Group = "none" | "owner" | "disk";

/** Keeps the repositories of a filter and matching the text. */
export function filterRepos(
  items: readonly GitHubRepo[],
  filter: RepoFilter,
  text: string,
): GitHubRepo[] {
  const needle = text.trim().toLowerCase();
  return items.filter((r) => {
    if (
      needle !== "" &&
      ![r.title, r.fullName, r.path, r.description].some((v) => v.toLowerCase().includes(needle))
    )
      return false;
    switch (filter) {
      case "all":
        return true;
      case "synced":
        return r.sync === "SYNCED";
      case "ahead":
        return r.ahead > 0;
      case "behind":
        return r.behind > 0 || r.remoteChanged;
      case "diverged":
        return r.sync === "DIVERGED";
      case "changes":
        return r.changes > 0;
      case "private":
        return r.visibility === "private" || r.visibility === "internal";
      case "public":
        return r.visibility === "public";
      case "unavailable":
        return r.level === 4;
      case "clones":
        return r.clones > 1;
      case "archived":
        return r.archived;
      case "forks":
        return r.fork;
    }
  });
}

/** Every local repository linked to GitHub, whatever the drive. */
export function RepositoriesTable({
  onOpenRepository,
}: {
  onOpenRepository: (projectId: string) => void;
}) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const repos = useGitHubRepositories();
  const status = useGitHubStatus();
  const connect = useConnectDialog((s) => s.show);
  const openLink = useExternalLink((s) => s.open);
  const [filter, setFilter] = useState<RepoFilter>("all");
  const [group, setGroup] = useState<Group>("none");
  const [text, setText] = useState("");
  const [selection, setSelection] = useState<Set<string>>(new Set());
  const items = useMemo(() => repos.data?.items ?? [], [repos.data]);
  const rows = useMemo(() => filterRepos(items, filter, text), [items, filter, text]);
  const refresh = useGitHubMutation((id: string) => ipc.github.refresh(id));
  const refreshAll = useGitHubMutation(() => ipc.github.refreshAll(), {
    onSuccess: () => toast.info(t("github:settings.refreshStarted")),
  });
  const gitOp = useGitHubMutation(({ id, op }: { id: string; op: "fetch" | "pull" | "push" }) =>
    op === "fetch"
      ? ipc.git.fetch(id)
      : op === "pull"
        ? ipc.git.pull(id, false)
        : ipc.git.push(id, { setUpstream: false, remote: "", forceWithLease: false, tags: false }),
  );
  const connected = repos.data?.connected ?? false;

  const menu = (r: GitHubRepo): MenuEntry[] => [
    {
      kind: "item",
      id: "open",
      icon: FolderGit2,
      label: t("github:table.openProject"),
      onSelect: () => {
        void navigate({ to: "/projects/$projectId", params: { projectId: r.projectId } });
      },
    },
    {
      kind: "item",
      id: "current",
      icon: GitPullRequest,
      label: t("github:table.openHere"),
      onSelect: () => {
        onOpenRepository(r.projectId);
      },
    },
    {
      kind: "item",
      id: "github",
      icon: ExternalLink,
      label: t("github:table.openOnGitHub"),
      onSelect: () => {
        openLink(r.htmlUrl || `https://github.com/${r.fullName}`);
      },
    },
    { kind: "separator", id: "s1" },
    ...(["fetch", "pull", "push"] as const).map((op): MenuEntry => ({
      kind: "item",
      id: op,
      label: t(`github:table.${op}`),
      onSelect: () => {
        gitOp.mutate({ id: r.projectId, op });
      },
    })),
    { kind: "separator", id: "s2" },
    {
      kind: "item",
      id: "refresh",
      icon: RefreshCw,
      label: t("github:table.refresh"),
      disabled: !connected,
      onSelect: () => {
        refresh.mutate(r.projectId);
      },
    },
  ];

  const columns: Column<GitHubRepo>[] = [
    {
      id: "name",
      header: t("github:table.columns.name"),
      width: 240,
      sortValue: (r) => r.fullName,
      cell: (r) => (
        <span className="flex min-w-0 flex-col">
          <span className="flex items-center gap-1.5 truncate font-medium">
            {r.fullName}
            {r.fork && <Badge>{t("github:table.fork")}</Badge>}
            {r.archived && <Badge tone="warning">{t("github:table.archived")}</Badge>}
            {r.renamedTo !== "" && (
              <Badge tone="warning">{t("github:table.renamed", { name: r.renamedTo })}</Badge>
            )}
          </span>
          <span className="text-faint truncate text-xs" title={r.description}>
            {r.description}
          </span>
        </span>
      ),
    },
    {
      id: "location",
      header: t("github:table.columns.location"),
      width: 220,
      sortValue: (r) => r.path,
      cell: (r) => (
        <span className="text-muted truncate font-mono text-xs" title={r.path}>
          {r.path}
          {r.clones > 1 && (
            <Badge className="ml-1.5">{t("github:table.clones", { count: r.clones })}</Badge>
          )}
        </span>
      ),
    },
    {
      id: "branch",
      header: t("github:table.columns.branch"),
      width: 160,
      sortValue: (r) => r.branch,
      cell: (r) => (
        <span className="flex min-w-0 flex-col text-xs">
          <span className="truncate">{r.detached ? t("github:table.detached") : r.branch}</span>
          <span className="text-faint truncate">{r.upstream || t("github:table.noUpstream")}</span>
        </span>
      ),
    },
    {
      id: "sync",
      header: t("github:table.columns.sync"),
      width: 210,
      sortValue: (r) => r.sync,
      cell: (r) => <SyncBadge repo={r} withSource />,
    },
    {
      id: "aheadBehind",
      header: t("github:table.columns.aheadBehind"),
      width: 90,
      sortValue: (r) => r.ahead + r.behind,
      cell: (r) =>
        r.hasAheadBehind ? (
          <span className="text-muted text-xs">
            ↑{r.ahead} ↓{r.behind}
          </span>
        ) : null,
    },
    {
      id: "last",
      header: t("github:table.columns.lastCommit"),
      width: 200,
      sortValue: (r) => r.lastCommitAt,
      cell: (r) =>
        r.lastCommitAt > 0 ? (
          <span className="flex min-w-0 flex-col text-xs">
            <span className="truncate">{r.lastCommitSubject}</span>
            <span className="text-faint">
              <RelativeTime date={r.lastCommitAt} />
            </span>
          </span>
        ) : null,
    },
    {
      id: "visibility",
      header: t("github:table.columns.visibility"),
      width: 90,
      sortValue: (r) => r.visibility,
      cell: (r) =>
        r.visibility ? (
          <Badge>{t(`github:visibility.${r.visibility}`, { defaultValue: r.visibility })}</Badge>
        ) : null,
    },
    {
      id: "access",
      header: t("github:table.columns.access"),
      width: 130,
      sortValue: (r) => r.level,
      cell: (r) => <AccessBadge repo={r} />,
    },
    {
      id: "actions",
      header: t("github:table.columns.actions"),
      hideHeader: true,
      width: 44,
      cell: (r) => (
        <DropdownMenu
          align="end"
          trigger={
            <IconButton
              size="xs"
              icon={MoreHorizontal}
              label={t("github:table.actions", { name: r.fullName })}
            />
          }
          items={menu(r)}
        />
      ),
    },
  ];

  return (
    <div className="flex h-full min-h-0 flex-col">
      {!connected && (
        <div
          role="status"
          className="border-border bg-info/10 text-info flex items-center gap-3 border-b px-4 py-2 text-sm"
        >
          <span className="flex-1">{t("github:table.notConnected")}</span>
          <Button
            size="sm"
            variant="primary"
            onClick={() => {
              connect();
            }}
          >
            {t("github:settings.connect")}
          </Button>
        </div>
      )}
      {status.data && !status.data.online && (
        <p
          role="status"
          className="border-border bg-warning/10 text-warning border-b px-4 py-1.5 text-xs"
        >
          {t("github:table.offline")}
        </p>
      )}
      <div className="flex flex-wrap items-center gap-2 px-4 py-2">
        <SearchInput
          value={text}
          onValueChange={setText}
          placeholder={t("github:table.search")}
          aria-label={t("github:table.search")}
          className="w-60"
        />
        <Select
          label={t("github:table.filter")}
          value={filter}
          onValueChange={setFilter}
          options={REPO_FILTERS.map((f) => ({ value: f, label: t(`github:filters.${f}`) }))}
          className="w-44"
        />
        <Select
          label={t("github:table.group")}
          value={group}
          onValueChange={setGroup}
          options={(["none", "owner", "disk"] as const).map((g) => ({
            value: g,
            label: t(`github:groups.${g}`),
          }))}
          className="w-44"
        />
        <span className="text-faint text-xs">
          {t("github:table.count", { count: rows.length })}
          {(repos.data?.localOnly ?? 0) > 0 && (
            <> · {t("github:table.localOnly", { count: repos.data?.localOnly ?? 0 })}</>
          )}
        </span>
        <span className="flex-1" />
        {selection.size > 0 && (
          <Button
            size="sm"
            onClick={() => {
              void ipc.git
                .fetchMany([...selection])
                .then(() => toast.info(t("git:all.fetchStarted", { count: selection.size })));
            }}
          >
            {t("github:table.fetchSelection", { count: selection.size })}
          </Button>
        )}
        <Button
          size="sm"
          variant="secondary"
          icon={RefreshCw}
          disabled={!connected}
          loading={refreshAll.isPending}
          onClick={() => {
            refreshAll.mutate();
          }}
        >
          {t("github:settings.refreshAll")}
        </Button>
      </div>
      <DataList
        rows={rows}
        columns={columns}
        getRowId={(r) => r.projectId}
        label={t("github:table.label")}
        selection={selection}
        onSelectionChange={setSelection}
        onActivate={(r) => {
          onOpenRepository(r.projectId);
        }}
        rowMenu={menu}
        {...(group === "none"
          ? {}
          : {
              groupBy: (r: GitHubRepo) =>
                group === "owner" ? r.owner : r.volumeId || r.path.slice(0, 2),
            })}
        defaultSort={{ columnId: "last", direction: "desc" }}
        empty={
          <EmptyState
            icon={GitPullRequest}
            title={items.length === 0 ? t("github:table.none") : t("github:table.noMatch")}
          />
        }
        className="min-h-0 flex-1"
      />
    </div>
  );
}
