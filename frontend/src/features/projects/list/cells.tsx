import { ArrowDown, ArrowUp, Check, Star, TriangleAlert } from "lucide-react";
import { useTranslation } from "react-i18next";

import { AppError } from "@/shared/lib/errors";
import type { ProjectSummary } from "@/shared/lib/ipc";
import { Badge, cn, Icon, TechIcon, techName, Tooltip, useErrorMessage } from "@/shared/ui";

import { useSetFavorite } from "../hooks";
import { shortPath } from "../path";
import { Highlight } from "./Highlight";

/** Star that pins or unpins a project. */
export function FavoriteToggle({ project }: { project: ProjectSummary }) {
  const { t } = useTranslation();
  const setFavorite = useSetFavorite();
  const label = project.favorite
    ? t("projects:favorite.remove", { name: project.title })
    : t("projects:favorite.add", { name: project.title });
  return (
    <button
      type="button"
      aria-pressed={project.favorite}
      aria-label={label}
      title={label}
      onClick={(event) => {
        event.stopPropagation();
        setFavorite.mutate({ id: project.id, favorite: !project.favorite });
      }}
      className={cn(
        "hover:text-fg flex size-5 items-center justify-center rounded-sm",
        project.favorite ? "text-warning" : "text-faint",
      )}
    >
      <Icon icon={Star} size="sm" className={project.favorite ? "fill-current" : ""} />
    </button>
  );
}

export function NameCell({
  project,
  highlight = [],
}: {
  project: ProjectSummary;
  /** Characters found by the search. */
  highlight?: readonly number[];
}) {
  const { t } = useTranslation();
  const modules = project.workspace?.modules ?? [];
  return (
    <span className="flex min-w-0 items-center gap-1.5">
      <span className="truncate font-medium">
        <Highlight text={project.title} indices={highlight} />
      </span>
      {project.status !== "active" && (
        <Badge tone="warning">{t(`projects:status.${project.status}`)}</Badge>
      )}
      {project.source === "manual" && <Badge>{t("projects:manual")}</Badge>}
      {project.workspace && modules.length > 0 && (
        <Tooltip content={modules.join(", ")}>
          <span tabIndex={0}>
            <Badge>
              {t("projects:workspace", {
                kind: techName(project.workspace.kind),
                count: modules.length,
              })}
            </Badge>
          </span>
        </Tooltip>
      )}
      {project.submodules > 0 && (
        <Badge>{t("projects:submodules", { count: project.submodules })}</Badge>
      )}
    </span>
  );
}

export function PathCell({ path }: { path: string }) {
  return (
    <span className="text-faint truncate font-mono text-xs" title={path}>
      {shortPath(path)}
    </span>
  );
}

export function LanguageCell({ language }: { language: string }) {
  if (language === "") return null;
  return (
    <span className="text-muted flex min-w-0 items-center gap-1.5">
      <TechIcon technology={language} size="sm" />
      <span className="truncate">{techName(language)}</span>
    </span>
  );
}

export function BranchCell({ project }: { project: ProjectSummary }) {
  const { t } = useTranslation();
  const git = project.git;
  if (!git) return null;
  if (git.detached) {
    return <span className="text-muted truncate text-xs italic">{t("projects:git.detached")}</span>;
  }
  return <span className="truncate font-mono text-xs">{git.branch}</span>;
}

/** Count with the colour of a Git state, e.g. "~3" for modified files. */
function Count({ value, symbol, className }: { value: number; symbol: string; className: string }) {
  if (value === 0) return null;
  return (
    <span aria-hidden className={cn("tabular-nums", className)}>
      {symbol}
      {value}
    </span>
  );
}

/** Changes, conflicts and position against the upstream, as small coloured counters. */
export function GitStateCell({ project }: { project: ProjectSummary }) {
  const { t } = useTranslation();
  const errorMessage = useErrorMessage();
  const git = project.git;
  if (!git || git.kind === "bare") return null;
  if (git.errorCode !== "") {
    const message = errorMessage(new AppError(git.errorCode, { program: "git" }));
    return (
      <Tooltip content={message}>
        <span className="text-warning flex items-center gap-1 text-xs" tabIndex={0}>
          <Icon icon={TriangleAlert} size="xs" />
          <span>{t("projects:git.unavailable")}</span>
        </span>
      </Tooltip>
    );
  }
  if (git.checkedAt === 0) {
    return <span className="text-faint text-xs">{t("projects:git.unknown")}</span>;
  }
  const modified = git.unstaged;
  const changes = git.staged + git.unstaged + git.untracked + git.conflicts;
  const summary = t("projects:git.summary", {
    conflicts: git.conflicts,
    staged: git.staged,
    modified,
    untracked: git.untracked,
  });
  const sync = git.hasAheadBehind
    ? t("projects:git.sync", { ahead: git.ahead, behind: git.behind })
    : t("projects:git.noUpstream");
  return (
    <span className="flex items-center gap-2 text-xs" role="img" aria-label={`${summary} ${sync}`}>
      {changes === 0 ? (
        <span aria-hidden className="text-git-added flex items-center gap-0.5">
          <Icon icon={Check} size="xs" />
          {t("projects:git.clean")}
        </span>
      ) : (
        <span className="flex items-center gap-1.5">
          <Count value={git.conflicts} symbol="!" className="text-git-conflict" />
          <Count value={git.staged} symbol="+" className="text-git-added" />
          <Count value={modified} symbol="~" className="text-git-modified" />
          <Count value={git.untracked} symbol="?" className="text-git-untracked" />
        </span>
      )}
      {git.hasAheadBehind && (git.ahead > 0 || git.behind > 0) && (
        <span aria-hidden className="text-muted flex items-center gap-0.5 tabular-nums">
          {git.ahead > 0 && (
            <span className="text-sync-ahead flex items-center">
              <Icon icon={ArrowUp} size="xs" />
              {git.ahead}
            </span>
          )}
          {git.behind > 0 && (
            <span className="text-sync-behind flex items-center">
              <Icon icon={ArrowDown} size="xs" />
              {git.behind}
            </span>
          )}
        </span>
      )}
    </span>
  );
}

export function GitHubCell({ project }: { project: ProjectSummary }) {
  const { t } = useTranslation();
  const remote = project.remote;
  if (!remote?.github) {
    return <span className="text-faint truncate text-xs">{t("projects:notOnGitHub")}</span>;
  }
  return (
    <span className="flex min-w-0 items-center gap-1.5">
      <TechIcon technology="github" size="sm" className="text-muted" />
      <span className="truncate">
        {remote.owner}/{remote.repo}
      </span>
      {remote.clones > 1 && <Badge>{t("projects:clones", { count: remote.clones })}</Badge>}
    </span>
  );
}

export function TagsCell({ project }: { project: ProjectSummary }) {
  const tags = project.tags ?? [];
  return (
    <span className="flex min-w-0 items-center gap-1 overflow-hidden">
      {tags.map((tag) => (
        <Badge key={tag.id}>{tag.name}</Badge>
      ))}
    </span>
  );
}
