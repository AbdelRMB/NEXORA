import { QueryClient } from "@tanstack/react-query";
import { createMemoryHistory } from "@tanstack/react-router";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";

import { App } from "@/app/App";
import { createAppRouter } from "@/app/router";
import { DiscoveryService, mockDiscovery, mockEmit } from "@/mocks/bindings";
import { initI18n } from "@/shared/i18n";
import { bindBackendEvents } from "@/shared/lib/events";
import type { DiscoveredProject, DiscoveryProgress, DiscoveryStatus } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { expectNoA11yViolations, renderWithProviders } from "@/test/render";

import { ProjectsView } from "./ProjectsView";

const project = (overrides: Partial<DiscoveredProject>): DiscoveredProject => ({
  id: "p",
  name: "app",
  path: "C:\\code\\app",
  status: "active",
  source: "discovered",
  kind: "repository",
  branch: "main",
  provider: "github",
  owner: "owner",
  repo: "app",
  github: true,
  clones: 1,
  technologies: ["go"],
  lastActivityAt: 0,
  foundAt: Date.now(),
  ...overrides,
});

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

  it("lists the GitHub projects and the folders added by hand", async () => {
    mockDiscovery.projects = [
      project({ id: "1", name: "app" }),
      project({
        id: "2",
        name: "notes",
        source: "manual",
        kind: "project",
        provider: "",
        owner: "",
        repo: "",
        github: false,
      }),
      project({ id: "3", name: "old", status: "missing" }),
    ];
    const { user, container } = renderWithProviders(<ProjectsView />);
    const list = await screen.findByRole("grid", { name: "GitHub projects" });
    expect(await within(list).findAllByText("owner/app")).toHaveLength(2);
    expect(within(list).getByText("Not on GitHub")).toBeInTheDocument();
    expect(within(list).getByText("Added manually")).toBeInTheDocument();
    expect(screen.getByText("3 projects")).toBeInTheDocument();

    await user.click(screen.getByRole("radio", { name: "Missing" }));
    expect(screen.getByText("1 project")).toBeInTheDocument();
    await expectNoA11yViolations(container);
  });

  it("deletes a project from the computer after typing its name", async () => {
    mockDiscovery.projects = [project({ id: "1", name: "app" })];
    const remove = vi.spyOn(DiscoveryService, "DeleteFromDisk");
    const { user } = renderWithProviders(<ProjectsView />);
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

  it("adds a folder chosen in the native dialog", async () => {
    mockDiscovery.pickedFolder = "D:\\work\\notes";
    const add = vi.spyOn(DiscoveryService, "AddProject");
    const { user } = renderWithProviders(<ProjectsView />);
    await user.click(screen.getByRole("button", { name: "Add a folder" }));
    await waitFor(() => {
      expect(add).toHaveBeenCalledWith("D:\\work\\notes");
    });
    expect(await screen.findByText("notes")).toBeInTheDocument();
  });

  it("refreshes the GitHub search without restarting", async () => {
    const start = vi.spyOn(DiscoveryService, "Start");
    const { user } = renderWithProviders(<ProjectsView />);
    await user.click(screen.getByRole("button", { name: "Refresh" }));
    expect(start).toHaveBeenCalled();
  });

  it("shows the search in progress", async () => {
    mockDiscovery.status = { running: true, jobId: "job", jobState: "running", progress } as never;
    renderWithProviders(<ProjectsView />);
    expect(
      await screen.findByText("Looking for GitHub projects… 1,200 folders read"),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Searching…/ })).toBeInTheDocument();
  });

  it("updates the status from progress events", () => {
    const client = new QueryClient();
    unbind = bindBackendEvents(client);
    mockEmit("discovery.progress", progress);
    const status = client.getQueryData<DiscoveryStatus>(queryKeys.discovery.status());
    expect(status?.running).toBe(true);
    expect(status?.progress?.totals.visited).toBe(1200);

    client.setQueryData(queryKeys.discovery.projects(), []);
    mockEmit("discovery.projectsDiscovered", { runId: "run", projects: [] });
    expect(client.getQueryState(queryKeys.discovery.projects())?.isInvalidated).toBe(true);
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
