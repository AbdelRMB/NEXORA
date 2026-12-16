import { Link } from "@tanstack/react-router";
import { FolderGit2 } from "lucide-react";
import { useTranslation } from "react-i18next";

import type { ProjectSummary } from "@/shared/lib/ipc";
import { cn, Icon, TechIcon, Tooltip } from "@/shared/ui";

import { useProjects } from "./hooks";

/** Favorites pinned in the sidebar, at most. */
const MAX_PINNED = 15;

function ProjectGlyph({ project }: { project: ProjectSummary }) {
  return project.language === "" ? (
    <Icon icon={FolderGit2} size="md" />
  ) : (
    <TechIcon technology={project.language} size="md" />
  );
}

function PinnedLink({ project, collapsed }: { project: ProjectSummary; collapsed: boolean }) {
  const link = (
    <Link
      to="/projects/$projectId"
      params={{ projectId: project.id }}
      aria-label={collapsed ? project.title : undefined}
      className={cn(
        "text-muted hover:bg-surface-hover hover:text-fg flex h-7 items-center gap-2.5 rounded-md text-sm",
        collapsed ? "justify-center" : "px-2",
      )}
      activeProps={{ className: "bg-surface text-fg font-medium", "aria-current": "page" }}
    >
      <ProjectGlyph project={project} />
      {!collapsed && <span className="flex-1 truncate">{project.title}</span>}
    </Link>
  );
  return (
    <li>
      {collapsed ? (
        <Tooltip content={project.title} side="right">
          {link}
        </Tooltip>
      ) : (
        link
      )}
    </li>
  );
}

/** The favorite projects, pinned under the sidebar entries. Nothing without favorites. */
export function FavoriteProjects({ collapsed }: { collapsed: boolean }) {
  const { t } = useTranslation();
  const { data } = useProjects({ favoritesOnly: true, limit: MAX_PINNED });
  const projects = data?.items ?? [];
  if (projects.length === 0) return null;
  const title = t("projects:favorites.title");
  return (
    <section aria-label={title} className="mt-3">
      {collapsed ? (
        <div className="border-border mx-1 mb-1 border-t" />
      ) : (
        <h2 className="text-faint mb-1 px-2 text-xs font-medium">{title}</h2>
      )}
      <ul className="flex flex-col gap-0.5">
        {projects.map((project) => (
          <PinnedLink key={project.id} project={project} collapsed={collapsed} />
        ))}
      </ul>
    </section>
  );
}
