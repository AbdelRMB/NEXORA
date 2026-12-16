import {
  createMemoryHistory,
  createRootRoute,
  createRoute,
  createRouter,
  RouterProvider,
} from "@tanstack/react-router";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactElement } from "react";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";

import { App } from "@/app/App";
import { createAppRouter } from "@/app/router";
import { useProjectList } from "@/features/projects";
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

  it("filters, searches and sorts the catalogue in the page", async () => {
    mockProjects.push(
      mockProject({ id: "1", title: "app", name: "app" }),
      mockProject({ id: "2", title: "old", name: "old", status: "missing" }),
      mockProject({ id: "3", title: "fav", name: "fav", favorite: true }),
      mockProject({ id: "4", title: "archive-me", name: "archive-me", status: "archived" }),
    );
    const list = vi.spyOn(ProjectsService, "List");
    const { user } = renderRouted(<ProjectsView />);
    expect(await screen.findByText("3 projects")).toBeInTheDocument();
    // The whole catalogue is read once, every status included.
    expect(list).toHaveBeenCalledWith(expect.objectContaining({ allStatuses: true }));

    await user.click(screen.getByRole("radio", { name: "Missing" }));
    expect(await screen.findByText("1 project")).toBeInTheDocument();
    expect(screen.getByText("old")).toBeInTheDocument();
    await user.click(screen.getByRole("radio", { name: "Archived" }));
    expect(await screen.findByText("archive-me")).toBeInTheDocument();
    await user.click(screen.getByRole("radio", { name: "Projects" }));

    // Filters menu: favorites only.
    await user.click(screen.getByRole("button", { name: "Filters" }));
    await user.click(await screen.findByRole("menuitemcheckbox", { name: "Favorites" }));
    await user.keyboard("{Escape}");
    expect(await screen.findByText("1 project found")).toBeInTheDocument();
    expect(screen.getByText("fav")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /Filters/ }));
    await user.click(await screen.findByRole("menuitem", { name: "Clear the filters" }));

    // Fuzzy search, with the found characters highlighted.
    fireEvent.change(screen.getByRole("searchbox", { name: "Search projects" }), {
      target: { value: "fv" },
    });
    expect(await screen.findByText("1 project found")).toBeInTheDocument();
    const marks = document.querySelectorAll("mark");
    expect([...marks].map((m) => m.textContent).join("")).toBe("fv");
  });

  it("reads every page of a large catalogue", async () => {
    for (let i = 0; i < 1001; i++) {
      mockProjects.push(mockProject({ id: String(i), title: `p${String(i).padStart(4, "0")}` }));
    }
    const list = vi.spyOn(ProjectsService, "List");
    renderRouted(<ProjectsView />);
    expect(await screen.findByText("1,001 projects")).toBeInTheDocument();
    expect(list).toHaveBeenLastCalledWith(expect.objectContaining({ offset: 1000 }));
  });

  it("groups the projects and keeps a saved view", async () => {
    mockProjects.push(
      mockProject({ id: "1", title: "api", language: "go" }),
      mockProject({ id: "2", title: "web", language: "typescript" }),
    );
    const { user } = renderRouted(<ProjectsView />);
    await screen.findByText("api");
    await user.click(screen.getByRole("combobox", { name: "Group by" }));
    await user.click(await screen.findByRole("option", { name: "Language" }));
    expect(await screen.findByText("Go · 1")).toBeInTheDocument();
    expect(screen.getByText("TypeScript · 1")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Views" }));
    await user.click(await screen.findByRole("menuitem", { name: "Save this view…" }));
    const dialog = await screen.findByRole("dialog", { name: "Save the view" });
    await user.type(within(dialog).getByRole("textbox", { name: "Name" }), "By language");
    await user.click(within(dialog).getByRole("button", { name: "Save" }));
    expect(useProjectList.getState().views.map((v) => v.name)).toEqual(["By language"]);
    // Persisted for the next start.
    expect(localStorage.getItem("nexora.projects.list")).toContain("By language");
  });

  it("acts on several selected projects", async () => {
    mockProjects.push(
      mockProject({ id: "1", title: "one" }),
      mockProject({ id: "2", title: "two" }),
    );
    const setStatus = vi.spyOn(ProjectsService, "SetStatus");
    const { user } = renderRouted(<ProjectsView />);
    fireEvent.click(await screen.findByText("one"));
    fireEvent.click(screen.getByText("two"), { ctrlKey: true });
    const bar = await screen.findByRole("toolbar", { name: "Selected projects" });
    expect(bar).toHaveTextContent("2 projects selected");
    await user.click(within(bar).getByRole("button", { name: "Actions" }));
    await user.click(await screen.findByRole("menuitem", { name: "Archive" }));
    await waitFor(() => {
      expect(setStatus).toHaveBeenCalledWith(["1", "2"], "archived");
    });
  });

  it("removes a project from NEXORA without touching the disk, and forgets it", async () => {
    mockProjects.push(mockProject({ id: "1", title: "app", path: "C:\\code\\app" }));
    const remove = vi.spyOn(ProjectsService, "Remove");
    const { user } = renderRouted(<ProjectsView />);
    await user.click(await screen.findByRole("button", { name: "Actions for app" }));
    await user.click(await screen.findByRole("menuitem", { name: "Remove from NEXORA…" }));
    const dialog = await screen.findByRole("dialog", { name: "Remove app from NEXORA?" });
    expect(dialog).toHaveTextContent("The files on the disk are not touched.");
    expect(
      within(dialog).getByRole("checkbox", { name: "Do not detect them again" }),
    ).toBeChecked();
    await user.click(within(dialog).getByRole("button", { name: "Remove" }));
    await waitFor(() => {
      expect(remove).toHaveBeenCalledWith(["1"], true);
    });
  });

  it("locates a missing project", async () => {
    mockProjects.push(mockProject({ id: "1", title: "gone", status: "missing" }));
    mockDiscovery.pickedFolder = "D:\\moved\\gone";
    const relocate = vi.spyOn(ProjectsService, "Relocate");
    const { user } = renderRouted(<ProjectsView />);
    await user.click(await screen.findByRole("button", { name: "Actions for gone" }));
    await user.click(await screen.findByRole("menuitem", { name: "Locate the folder…" }));
    await waitFor(() => {
      expect(relocate).toHaveBeenCalledWith("1", "D:\\moved\\gone");
    });
  });

  it("opens the project in the editor with Ctrl+Enter and pins it with F", async () => {
    mockProjects.push(mockProject({ id: "1", title: "app" }));
    const open = vi.spyOn(ProjectsService, "Open");
    const favorites = vi.spyOn(ProjectsService, "SetFavorites");
    renderRouted(<ProjectsView />);
    await screen.findByText("app");
    const grid = screen.getByRole("grid");
    fireEvent.keyDown(grid, { key: "Enter", ctrlKey: true });
    fireEvent.keyDown(grid, { key: "f" });
    await waitFor(() => {
      expect(open).toHaveBeenCalledWith("1", "editor");
    });
    expect(favorites).toHaveBeenCalledWith(["1"], true);
  });

  it("shows the projects as cards", async () => {
    mockProjects.push(mockProject({ id: "1", title: "app" }));
    const { user } = renderRouted(<ProjectsView />);
    await screen.findByText("app");
    await user.click(screen.getByRole("radio", { name: "Cards" }));
    expect(await screen.findByRole("button", { name: "app" })).toBeInTheDocument();
    expect(useProjectList.getState().layout).toBe("grid");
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
    await user.click(await screen.findByRole("menuitem", { name: /^Open in terminal/ }));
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
