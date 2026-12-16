import {
  createHashHistory,
  createRootRoute,
  createRoute,
  createRouter,
  lazyRouteComponent,
  redirect,
} from "@tanstack/react-router";

import { AppShell } from "@/app/layout/AppShell";
import { NAV_ITEMS } from "@/app/layout/nav";
import { DashboardView } from "@/app/views/DashboardView";
import { ModuleView } from "@/app/views/ModuleView";
import { RouteError } from "@/app/views/RouteError";
import { AppearanceSettings } from "@/app/views/settings/AppearanceSettings";
import { GeneralSettings } from "@/app/views/settings/GeneralSettings";
import { GitHubSettings } from "@/app/views/settings/GitHubSettings";
import { ProjectsSettings } from "@/app/views/settings/ProjectsSettings";
import { SettingsLayout } from "@/app/views/settings/SettingsLayout";
import { TerminalSettings } from "@/app/views/settings/TerminalSettings";
import { AllRepositories, GitView } from "@/features/git";
import { GitHubCommitExtras, GitHubPage, ProjectGitHubTab } from "@/features/github";
import {
  ComingSoonTab,
  ProjectOverview,
  ProjectSettingsTab,
  ProjectsView,
  ProjectView,
  useProject,
} from "@/features/projects";
import { ProjectTerminals, TerminalsView } from "@/features/terminal";

declare module "@tanstack/react-router" {
  interface StaticDataRouteOption {
    /** Translation key of the breadcrumb entry. */
    titleKey?: string;
  }
  interface Register {
    router: typeof router;
  }
}

const LAST_ROUTE_KEY = "nexora.lastRoute";

/** Last visited route, restored at startup. */
export function lastRoute(): string {
  const saved = localStorage.getItem(LAST_ROUTE_KEY);
  return saved?.startsWith("/") && saved !== "/" && !saved.startsWith("/__dev")
    ? saved
    : "/dashboard";
}

const rootRoute = createRootRoute({ component: AppShell });

const indexRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/",
  beforeLoad: () => {
    // eslint-disable-next-line @typescript-eslint/only-throw-error -- TanStack Router API
    throw redirect({ to: lastRoute() });
  },
});

const navItem = (id: string) => {
  const item = NAV_ITEMS.find((entry) => entry.id === id);
  if (!item) throw new Error(`Unknown navigation item ${id}`);
  return item;
};

const dashboardRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/dashboard",
  staticData: { titleKey: "shell:nav.dashboard" },
  component: DashboardView,
});

/** Modules built in later phases: one placeholder route each. */
const githubRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/github",
  staticData: { titleKey: "shell:nav.github" },
  component: GitHubPage,
});

const terminalsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/terminals",
  staticData: { titleKey: "shell:nav.terminals" },
  component: TerminalsView,
});

const moduleRoutes = ["tasks", "notes", "snippets", "environments", "search", "extensions"].map(
  (id) => {
    const item = navItem(id);
    return createRoute({
      getParentRoute: () => rootRoute,
      path: item.to,
      staticData: { titleKey: item.labelKey },
      component: () => <ModuleView icon={item.icon} titleKey={item.labelKey} />,
    });
  },
);

const projectsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/projects",
  staticData: { titleKey: "shell:nav.projects" },
});

/** The GitHub repositories found on this computer. */
const projectsIndexRoute = createRoute({
  getParentRoute: () => projectsRoute,
  path: "/",
  component: ProjectsView,
});

/** Projects › Git: every repository. */
const repositoriesRoute = createRoute({
  getParentRoute: () => projectsRoute,
  path: "git",
  component: AllRepositories,
});

const projectRoute = createRoute({
  getParentRoute: () => projectsRoute,
  path: "$projectId",
  component: function ProjectRoute() {
    const { projectId } = projectRoute.useParams();
    return <ProjectView projectId={projectId} />;
  },
});

const projectSection = <P extends string>(path: P, component: () => React.ReactNode) =>
  createRoute({ getParentRoute: () => projectRoute, path, component });

const projectSections = [
  projectSection("files", () => <ComingSoonTab module="files" />),
  projectSection("git", function ProjectGitTab() {
    const { projectId } = projectRoute.useParams();
    return <GitView projectId={projectId} commitExtras={GitHubCommitExtras} />;
  }),
  projectSection("github", function ProjectGitHub() {
    const { projectId } = projectRoute.useParams();
    const project = useProject(projectId);
    return <ProjectGitHubTab projectId={projectId} title={project.data?.summary.title ?? ""} />;
  }),
  projectSection("terminals", function ProjectTerminalsSection() {
    const { projectId } = projectRoute.useParams();
    return <ProjectTerminals projectId={projectId} />;
  }),
  projectSection("tasks", () => <ComingSoonTab module="tasks" />),
  projectSection("notes", () => <ComingSoonTab module="notes" />),
  projectSection("settings", ProjectSettingsTab),
];

const projectIndexRoute = createRoute({
  getParentRoute: () => projectRoute,
  path: "/",
  component: ProjectOverview,
});

const settingsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/settings",
  staticData: { titleKey: "shell:nav.settings" },
  component: SettingsLayout,
});

const settingsIndexRoute = createRoute({
  getParentRoute: () => settingsRoute,
  path: "/",
  beforeLoad: () => {
    // eslint-disable-next-line @typescript-eslint/only-throw-error -- TanStack Router API
    throw redirect({ to: "/settings/general" });
  },
});

const generalSettingsRoute = createRoute({
  getParentRoute: () => settingsRoute,
  path: "general",
  staticData: { titleKey: "settings:sections.general" },
  component: GeneralSettings,
});

const appearanceSettingsRoute = createRoute({
  getParentRoute: () => settingsRoute,
  path: "appearance",
  staticData: { titleKey: "settings:sections.appearance" },
  component: AppearanceSettings,
});

const projectsSettingsRoute = createRoute({
  getParentRoute: () => settingsRoute,
  path: "projects",
  staticData: { titleKey: "settings:sections.projects" },
  component: ProjectsSettings,
});

const githubSettingsRoute = createRoute({
  getParentRoute: () => settingsRoute,
  path: "github",
  staticData: { titleKey: "settings:sections.github" },
  component: GitHubSettings,
});

const terminalSettingsRoute = createRoute({
  getParentRoute: () => settingsRoute,
  path: "terminal",
  staticData: { titleKey: "settings:sections.terminal" },
  component: TerminalSettings,
});

/** Component gallery, development builds only (removed from production bundles). */
const devRoutes = import.meta.env.DEV
  ? [
      createRoute({
        getParentRoute: () => rootRoute,
        path: "/__dev/ui",
        staticData: { titleKey: "dev:gallery.title" },
        component: lazyRouteComponent(() => import("@/app/views/dev/UiGallery"), "UiGallery"),
      }),
    ]
  : [];

const routeTree = rootRoute.addChildren([
  indexRoute,
  dashboardRoute,
  projectsRoute.addChildren([
    projectsIndexRoute,
    repositoriesRoute,
    projectRoute.addChildren([projectIndexRoute, ...projectSections]),
  ]),
  githubRoute,
  terminalsRoute,
  ...moduleRoutes,
  settingsRoute.addChildren([
    settingsIndexRoute,
    generalSettingsRoute,
    appearanceSettingsRoute,
    projectsSettingsRoute,
    terminalSettingsRoute,
    githubSettingsRoute,
  ]),
  ...devRoutes,
]);

export function createAppRouter(history = createHashHistory()) {
  const instance = createRouter({
    routeTree,
    history,
    defaultPreload: false,
    defaultErrorComponent: RouteError,
  });
  instance.subscribe("onResolved", ({ toLocation }) => {
    localStorage.setItem(LAST_ROUTE_KEY, toLocation.pathname);
  });
  return instance;
}

export const router = createAppRouter();
