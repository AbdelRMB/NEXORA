import {
  Blocks,
  Braces,
  FileKey,
  FolderGit2,
  GitPullRequest,
  LayoutDashboard,
  ListTodo,
  NotebookPen,
  Search,
  Settings,
  SquareTerminal,
} from "lucide-react";

import type { StatusState } from "@/shared/state/status";
import type { LucideIcon } from "@/shared/ui";

export interface NavItem {
  id: string;
  to: string;
  icon: LucideIcon;
  labelKey: string;
  /** Status counter shown as a badge. */
  badge?: keyof Pick<StatusState, "unreadNotifications" | "overdueTasks">;
  /** Settings can never be hidden, so the sidebar can always be restored. */
  locked?: boolean;
}

export const NAV_ITEMS: readonly NavItem[] = [
  {
    id: "dashboard",
    to: "/dashboard",
    icon: LayoutDashboard,
    labelKey: "shell:nav.dashboard",
    badge: "unreadNotifications",
  },
  { id: "projects", to: "/projects", icon: FolderGit2, labelKey: "shell:nav.projects" },
  { id: "github", to: "/github", icon: GitPullRequest, labelKey: "shell:nav.github" },
  { id: "terminals", to: "/terminals", icon: SquareTerminal, labelKey: "shell:nav.terminals" },
  { id: "tasks", to: "/tasks", icon: ListTodo, labelKey: "shell:nav.tasks", badge: "overdueTasks" },
  { id: "notes", to: "/notes", icon: NotebookPen, labelKey: "shell:nav.notes" },
  { id: "snippets", to: "/snippets", icon: Braces, labelKey: "shell:nav.snippets" },
  { id: "environments", to: "/environments", icon: FileKey, labelKey: "shell:nav.environments" },
  { id: "search", to: "/search", icon: Search, labelKey: "shell:nav.search" },
  { id: "extensions", to: "/extensions", icon: Blocks, labelKey: "shell:nav.extensions" },
  { id: "settings", to: "/settings", icon: Settings, labelKey: "shell:nav.settings", locked: true },
];

export const NAV_IDS = NAV_ITEMS.map((item) => item.id);
