import { Link, Outlet } from "@tanstack/react-router";
import { FolderGit2 } from "lucide-react";
import { useTranslation } from "react-i18next";

import { ViewHeader } from "@/app/views/ViewHeader";

const TABS = [
  { to: "/projects/$projectId", labelKey: "views:project.overview", exact: true },
  { to: "/projects/$projectId/git", labelKey: "views:project.git", exact: false },
  { to: "/projects/$projectId/github", labelKey: "views:project.github", exact: false },
  { to: "/projects/$projectId/terminals", labelKey: "views:project.terminals", exact: false },
  { to: "/projects/$projectId/tasks", labelKey: "views:project.tasks", exact: false },
  { to: "/projects/$projectId/notes", labelKey: "views:project.notes", exact: false },
] as const;

/** Layout of a project: header and nested views (/projects/$id/git…). */
export function ProjectView({ projectId }: { projectId: string }) {
  const { t } = useTranslation();
  return (
    <div className="flex h-full flex-col">
      <ViewHeader icon={FolderGit2} title={projectId} />
      <nav
        aria-label={t("views:project.sections")}
        className="border-border flex gap-1 border-b px-2"
      >
        {TABS.map((tab) => (
          <Link
            key={tab.to}
            to={tab.to}
            params={{ projectId }}
            activeOptions={{ exact: tab.exact }}
            className="text-muted hover:text-fg -mb-px flex h-8 items-center border-b-2 border-transparent px-2 text-sm font-medium"
            activeProps={{ className: "text-fg border-accent", "aria-current": "page" }}
          >
            {t(tab.labelKey)}
          </Link>
        ))}
      </nav>
      <div className="min-h-0 flex-1 overflow-auto">
        <Outlet />
      </div>
    </div>
  );
}
