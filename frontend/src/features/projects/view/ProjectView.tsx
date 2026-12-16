import { Link, Outlet, useLocation } from "@tanstack/react-router";
import {
  Code,
  Copy,
  FolderGit2,
  FolderOpen,
  GitBranch,
  MoreHorizontal,
  SquareTerminal,
} from "lucide-react";
import { useEffect } from "react";
import { useTranslation } from "react-i18next";

import { toAppError } from "@/shared/lib/errors";
import { ipc } from "@/shared/lib/ipc";
import {
  Badge,
  Button,
  DropdownMenu,
  EmptyState,
  ErrorState,
  IconButton,
  Skeleton,
  TechIcon,
  techName,
  toast,
} from "@/shared/ui";

import { useProjectCommands } from "../actions/commands";
import { useProjectMenu } from "../actions/menu";
import { ProjectDialogs } from "../actions/ProjectDialogs";
import { useProject } from "../hooks";
import { FavoriteToggle } from "../list/cells";
import { ProjectContext } from "./context";
import { PROJECT_TABS, type ProjectTab, tabPath, useProjectTabs } from "./tab-store";

/** The tab shown by a location of a project ("/projects/x/git" → git). */
function tabOf(pathname: string, projectId: string): ProjectTab {
  const rest = pathname.split(`/projects/${projectId}`)[1]?.replace(/^\/+/, "").split("/")[0] ?? "";
  return (PROJECT_TABS as readonly string[]).includes(rest) ? (rest as ProjectTab) : "overview";
}

/**
 * A project: header (name, path, branch, badges, quick actions) and its
 * tabs (/projects/$id/<tab>). The tabs read the project from
 * ProjectContext.
 */
export function ProjectView({ projectId }: { projectId: string }) {
  const { t } = useTranslation();
  const query = useProject(projectId);
  const commands = useProjectCommands();
  const menu = useProjectMenu();
  const { pathname } = useLocation();
  const remember = useProjectTabs((s) => s.remember);
  const tab = tabOf(pathname, projectId);

  useEffect(() => {
    remember(projectId, tab);
  }, [projectId, tab, remember]);

  if (query.isPending) {
    return (
      <div className="flex flex-col gap-2 p-4">
        <Skeleton className="h-8 w-64" />
        <Skeleton className="h-6" />
      </div>
    );
  }
  if (query.isError) {
    return toAppError(query.error).code === "NOT_FOUND" ? (
      <EmptyState icon={FolderGit2} title={t("views:project.notFound")} className="h-full" />
    ) : (
      <ErrorState error={query.error} onRetry={() => void query.refetch()} />
    );
  }

  const project = query.data;
  const summary = project.summary;
  const present = summary.status !== "missing" && summary.status !== "volume_unavailable";
  const git = summary.git;

  return (
    <ProjectContext.Provider value={project}>
      <div className="flex h-full flex-col">
        <header className="border-border flex flex-col gap-2 border-b px-4 pt-3 pb-2">
          <div className="flex min-w-0 items-center gap-2">
            {summary.language ? (
              <TechIcon technology={summary.language} size="md" labelled />
            ) : (
              <FolderGit2 aria-hidden className="text-muted size-5" />
            )}
            <h1 className="truncate text-lg font-semibold">{summary.title}</h1>
            <FavoriteToggle project={summary} />
            {summary.status !== "active" && (
              <Badge tone="warning">{t(`projects:status.${summary.status}`)}</Badge>
            )}
            {/* Data, not interface text: repository and language names. */}
            <span data-selectable className="flex items-center gap-1.5">
              {summary.remote?.github && (
                <Badge>
                  {summary.remote.owner}/{summary.remote.repo}
                </Badge>
              )}
              {summary.language && <Badge>{techName(summary.language)}</Badge>}
            </span>
            <span className="flex-1" />
            {present && (
              <>
                <Button
                  size="xs"
                  variant="primary"
                  icon={Code}
                  onClick={() => {
                    commands.openIn([summary], "editor");
                  }}
                >
                  {t("projects:open.editor")}
                </Button>
                <IconButton
                  size="xs"
                  icon={FolderOpen}
                  label={t("projects:open.explorer")}
                  onClick={() => {
                    commands.openIn([summary], "explorer");
                  }}
                />
                <IconButton
                  size="xs"
                  icon={SquareTerminal}
                  label={t("projects:terminal.action")}
                  onClick={() => {
                    commands.terminal(summary);
                  }}
                />
              </>
            )}
            <DropdownMenu
              align="end"
              trigger={
                <IconButton
                  size="xs"
                  icon={MoreHorizontal}
                  label={t("projects:actions", { name: summary.title })}
                />
              }
              items={menu([summary])}
            />
          </div>
          <div className="text-muted flex min-w-0 items-center gap-3 text-xs">
            <span className="truncate font-mono" data-selectable title={summary.path}>
              {summary.path}
            </span>
            <IconButton
              size="xs"
              icon={Copy}
              label={t("views:project.copyPath")}
              onClick={() => {
                void ipc.clipboard.writeText(summary.path).then(() => {
                  toast.success(t("views:project.pathCopied"));
                });
              }}
            />
            {git && git.branch !== "" && (
              <span className="flex items-center gap-1" data-selectable>
                <GitBranch aria-hidden className="size-3.5" />
                {git.branch}
              </span>
            )}
          </div>
        </header>
        <nav
          aria-label={t("views:project.sections")}
          className="border-border flex gap-1 border-b px-2"
        >
          {PROJECT_TABS.map((id) => (
            <Link
              key={id}
              to={tabPath(id)}
              params={{ projectId }}
              activeOptions={{ exact: id === "overview" }}
              className="text-muted hover:text-fg -mb-px flex h-8 items-center border-b-2 border-transparent px-2 text-sm font-medium"
              activeProps={{ className: "text-fg border-accent", "aria-current": "page" }}
            >
              {t(`views:project.tabs.${id}`)}
            </Link>
          ))}
        </nav>
        <div className="min-h-0 flex-1 overflow-auto">
          <Outlet />
        </div>
        <ProjectDialogs />
      </div>
    </ProjectContext.Provider>
  );
}
