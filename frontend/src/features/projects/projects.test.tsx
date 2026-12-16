import {
  createMemoryHistory,
  createRootRoute,
  createRoute,
  createRouter,
  RouterProvider,
} from "@tanstack/react-router";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactElement } from "react";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";

import { App } from "@/app/App";
import { createAppRouter } from "@/app/router";
import { terminalController } from "@/features/terminal";
import {
  DiscoveryService,
  GitService,
  mockDiscovery,
  mockEmit,
  mockGit,
  mockProject,
  mockProjects,
  ProjectsService,
} from "@/mocks/bindings";
import { initI18n } from "@/shared/i18n";
import { bindBackendEvents } from "@/shared/lib/events";
import type { DiscoveryProgress, DiscoveryStatus } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { createTestQueryClient } from "@/test/factories";
import { expectNoA11yViolations, renderWithProviders } from "@/test/render";

import { ProjectsView } from "./list/ProjectsView";

const totals = {
  visited: 1200,
  pruned: 10,
  denied: 2,
  errors: 0,
  repos: 3,
  github: 2,
  projects: 0,
};
const progress: DiscoveryProgress = {
  runId: "run",
  mode: "full_computer",
  startedAt: Date.now(),
  elapsedMs: 4000,
  totals,
  roots: [{ path: "C:\\", state: "running", current: "C:\\code", perSecond: 300, totals }],
};

/** Renders a view inside a router, as the list links to project pages. */
function renderRouted(ui: ReactElement) {
  const root = createRootRoute();
  const index = createRoute({ getParentRoute: () => root, path: "/", component: () => ui });
  const project = createRoute({
    getParentRoute: () => root,
    path: "/projects/$projectId",
    component: () => null,
  });
  const router = createRouter({
    routeTree: root.addChildren([index, project]),
    history: createMemoryHistory({ initialEntries: ["/"] }),
  });
  return { router, ...renderWithProviders(<RouterProvider router={router} />) };
}

describe("projects", () => {
  // jsdom has no layout: give elements a height so the virtualised lists
  // render their rows.
  const clientHeight = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "clientHeight");
  beforeAll(async () => {
    Object.defineProperty(HTMLElement.prototype, "clientHeight", {
      configurable: true,
      get: () => 480,
    });
    await initI18n("en");
  });
  afterAll(() => {
    if (clientHeight) Object.defineProperty(HTMLElement.prototype, "clientHeight", clientHeight);
  });

  let unbind: () => void = () => undefined;
  afterEach(() => {
    unbind();
  });

  it("lists the projects with their language, Git state and GitHub repository", async () => {
    const git = mockProject().git;
    if (!git) throw new Error("mock without Git");
    mockProjects.push(
      mockProject({
        id: "1",
        name: "app",
        title: "app",
        language: "typescript",
        path: "C:\\Users\\me\\code\\work\\app",
        git: { ...git, staged: 1, unstaged: 2, untracked: 3, ahead: 2, behind: 1 },
        remote: {
          provider: "github",
          host: "github.com",
          owner: "owner",
          repo: "app",
          github: true,
          clones: 2,
        },
      }),
      mockProject({
        id: "2",
        name: "notes",
        title: "notes",
        source: "manual",
        language: "",
        git: null,
        remote: null,
      }),
      mockProject({ id: "3", name: "old", title: "old", status: "missing" }),
      mockProject({
        id: "4",
        name: "locked",
        title: "locked",
        git: { ...git, errorCode: "GIT_DUBIOUS_OWNERSHIP" },
      }),
    );
    const { container } = renderRouted(<ProjectsView />);
    const list = await screen.findByRole("grid", { name: "GitHub projects" });
    expect(await within(list).findAllByText("owner/app")).toHaveLength(3);
    expect(within(list).getByText("2 clones")).toBeInTheDocument();
    expect(within(list).getByText("TypeScript")).toBeInTheDocument();
    expect(within(list).getByText("C:\\…\\work\\app")).toBeInTheDocument();
    expect(
      within(list).getByRole("img", {
        name: "1 staged, 2 modified, 3 untracked. 2 commits ahead, 1 behind.",
      }),
    ).toBeInTheDocument();
    expect(within(list).getByText("Not on GitHub")).toBeInTheDocument();
    expect(within(list).getByText("Added manually")).toBeInTheDocument();
    expect(within(list).getByText("Missing")).toBeInTheDocument();
    expect(within(list).getByText("Unavailable")).toBeInTheDocument();
    expect(screen.getByText("4 projects")).toBeInTheDocument();
    await expectNoA11yViolations(container);
  });

  it("filters the missing projects and the favorites on the backend", async () => {
    mockProjects.push(
      mockProject({ id: "1", title: "app" }),
      mockProject({ id: "2", title: "old", status: "missing" }),
      mockProject({ id: "3", title: "fav", favorite: true }),
    );
    const list = vi.spyOn(ProjectsService, "List");
    const { user } = renderRouted(<ProjectsView />);
    expect(await screen.findByText("3 projects")).toBeInTheDocument();
    await user.click(screen.getByRole("radio", { name: "Missing" }));
    expect(await screen.findByText("1 project")).toBeInTheDocument();
    expect(list).toHaveBeenLastCalledWith(
      expect.objectContaining({ statuses: ["missing", "volume_unavailable"] }),
    );
    await user.click(screen.getByRole("radio", { name: "Favorites" }));
    await waitFor(() => {
      expect(list).toHaveBeenLastCalledWith(expect.objectContaining({ favoritesOnly: true }));
    });
    expect(await screen.findByText("fav")).toBeInTheDocument();
  });

  it("loads the projects beyond the first page on demand", async () => {
    for (let i = 0; i < 1001; i++) {
      mockProjects.push(mockProject({ id: String(i), title: `p${String(i).padStart(4, "0")}` }));
    }
    const list = vi.spyOn(ProjectsService, "List");
    const { user } = renderRouted(<ProjectsView />);
    expect(await screen.findByText("1,000 of 1,001 projects shown")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Load more" }));
    await waitFor(() => {
      expect(list).toHaveBeenLastCalledWith(expect.objectContaining({ offset: 1000 }));
    });
    await waitFor(() => {
      expect(screen.queryByRole("button", { name: "Load more" })).not.toBeInTheDocument();
    });
  });

  it("pins a project to the favorites", async () => {
    mockProjects.push(mockProject({ id: "1", title: "app" }));
    const setFavorite = vi.spyOn(ProjectsService, "SetFavorite");
    const { user } = renderRouted(<ProjectsView />);
    await user.click(await screen.findByRole("button", { name: "Pin app to the sidebar" }));
    expect(setFavorite).toHaveBeenCalledWith("1", true);
    expect(
      await screen.findByRole("button", { name: "Unpin app from the sidebar" }),
    ).toHaveAttribute("aria-pressed", "true");
  });

  it("opens a project with Enter", async () => {
    mockProjects.push(mockProject({ id: "1", title: "app" }));
    const { router, user } = renderRouted(<ProjectsView />);
    const list = await screen.findByRole("grid", { name: "GitHub projects" });
    await within(list).findByText("app");
    list.focus();
    await user.keyboard("{Enter}");
    await waitFor(() => {
      expect(router.state.location.pathname).toBe("/projects/1");
    });
  });

  it("explains that Git is missing", async () => {
    mockGit.info = {
      available: false,
      version: "",
      minimum: "2.30.0",
      errorCode: "GIT_NOT_INSTALLED",
    };
    renderRouted(<ProjectsView />);
    expect(
      await screen.findByText(/Git was not found on this computer. Install Git 2.30.0 or later/),
    ).toBeInTheDocument();
  });

  it("counts the submodules of a repository", async () => {
    mockProjects.push(mockProject({ id: "1", title: "app", submodules: 2 }));
    renderRouted(<ProjectsView />);
    expect(await screen.findByText("2 submodules")).toBeInTheDocument();
  });

  it("shows the modules of a monorepo", async () => {
    mockProjects.push(
      mockProject({
        id: "1",
        title: "mono",
        workspace: { kind: "pnpm", modules: ["apps/api", "apps/web"] },
      }),
    );
    renderRouted(<ProjectsView />);
    expect(await screen.findByText("pnpm monorepo · 2 modules")).toBeInTheDocument();
  });

  it("opens a terminal in the folder of a project", async () => {
    mockProjects.push(mockProject({ id: "1", title: "app" }));
    const open = vi.spyOn(terminalController, "openInProject").mockResolvedValue();
    const { user } = renderRouted(<ProjectsView />);
    await user.click(await screen.findByRole("button", { name: "Actions for app" }));
    await user.click(await screen.findByRole("menuitem", { name: "Open in terminal" }));
    expect(open).toHaveBeenCalledWith({ id: "1", title: "app" });
  });

  it("deletes a project from the computer after typing its name", async () => {
    mockProjects.push(mockProject({ id: "1", name: "app", title: "app" }));
    const remove = vi.spyOn(DiscoveryService, "DeleteFromDisk");
    const { user } = renderRouted(<ProjectsView />);
    await user.click(await screen.findByRole("button", { name: "Actions for app" }));
    await user.click(await screen.findByRole("menuitem", { name: "Delete from this computer…" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent("Recycle Bin");
    const confirm = within(dialog).getByRole("button", { name: "Delete" });
    expect(confirm).toBeDisabled();
    await user.type(within(dialog).getByRole("textbox"), "app");
    await user.click(confirm);
    await waitFor(() => {
      expect(remove).toHaveBeenCalledWith("1");
    });
  });

  it("adds a folder chosen in the native dialog and reads its Git status", async () => {
    mockDiscovery.pickedFolder = "D:\\work\\notes";
    const add = vi.spyOn(DiscoveryService, "AddProject");
    const status = vi.spyOn(GitService, "Status");
    const { user } = renderRouted(<ProjectsView />);
    await user.click(await screen.findByRole("button", { name: "Add a folder" }));
    await waitFor(() => {
      expect(add).toHaveBeenCalledWith("D:\\work\\notes");
    });
    expect(status).toHaveBeenCalledWith("manual-1");
    expect(await screen.findByText("notes")).toBeInTheDocument();
  });

  it("refreshes the GitHub search without restarting", async () => {
    const start = vi.spyOn(DiscoveryService, "Start");
    const { user } = renderRouted(<ProjectsView />);
    await user.click(await screen.findByRole("button", { name: "Refresh" }));
    expect(start).toHaveBeenCalled();
  });

  it("shows the search in progress", async () => {
    mockDiscovery.status = { running: true, jobId: "job", jobState: "running", progress } as never;
    renderRouted(<ProjectsView />);
    expect(
      await screen.findByText("Looking for GitHub projects… 1,200 folders read"),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Searching…/ })).toBeInTheDocument();
  });

  it("updates the status and the list from events", () => {
    const client = createTestQueryClient();
    unbind = bindBackendEvents(client);
    mockEmit("discovery.progress", progress);
    const status = client.getQueryData<DiscoveryStatus>(queryKeys.discovery.status());
    expect(status?.running).toBe(true);
    expect(status?.progress?.totals.visited).toBe(1200);

    for (const event of ["discovery.projectsDiscovered", "git.statusChanged"] as const) {
      client.setQueryData(queryKeys.projects.list({}), { items: [] });
      mockEmit(event, { runId: "run", projects: [], projectIds: [] });
      expect(client.getQueryState(queryKeys.projects.list({}))?.isInvalidated).toBe(true);
    }
  });

  it("pins the favorites in the sidebar", async () => {
    mockProjects.push(mockProject({ id: "fav", title: "pinned", favorite: true, language: "go" }));
    const router = createAppRouter(createMemoryHistory({ initialEntries: ["/dashboard"] }));
    const user = userEvent.setup();
    render(<App router={router} />);
    const favorites = await screen.findByRole("region", { name: "Favorites" });
    await user.click(within(favorites).getByRole("link", { name: /pinned/ }));
    await waitFor(() => {
      expect(router.state.location.pathname).toBe("/projects/fav");
    });
  });

  it("opens Projects from the status bar", async () => {
    const router = createAppRouter(createMemoryHistory({ initialEntries: ["/dashboard"] }));
    const user = userEvent.setup();
    render(<App router={router} />);
    const bar = await screen.findByRole("contentinfo", { name: "Status bar" });
    await user.click(within(bar).getByRole("link", { name: /Projects up to date/ }));
    await waitFor(() => {
      expect(router.state.location.pathname).toBe("/projects");
    });
  });
});
