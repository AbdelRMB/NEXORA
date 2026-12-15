import { QueryClient } from "@tanstack/react-query";
import { createMemoryHistory } from "@tanstack/react-router";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";

import { App } from "@/app/App";
import { createAppRouter } from "@/app/router";
import {
  DiscoveryService,
  mockDiscovery,
  mockEmit,
  mockSettings,
  SettingsService,
} from "@/mocks/bindings";
import { initI18n } from "@/shared/i18n";
import { bindBackendEvents } from "@/shared/lib/events";
import type { DiscoveredProject, DiscoveryProgress, DiscoveryStatus } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { expectNoA11yViolations, renderWithProviders } from "@/test/render";

import { DiscoveryView } from "./DiscoveryView";

const project = (overrides: Partial<DiscoveredProject>): DiscoveredProject => ({
  id: "p",
  name: "app",
  path: "C:\\code\\app",
  status: "active",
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

const progress: DiscoveryProgress = {
  runId: "run",
  mode: "full_computer",
  startedAt: Date.now(),
  elapsedMs: 4000,
  totals: { visited: 1200, pruned: 10, denied: 2, errors: 0, repos: 3, github: 2, projects: 1 },
  roots: [
    {
      path: "C:\\Users\\me",
      state: "running",
      current: "C:\\Users\\me\\code",
      perSecond: 300,
      totals: { visited: 1200, pruned: 10, denied: 2, errors: 0, repos: 3, github: 2, projects: 1 },
    },
  ],
};

function renderApp(path = "/dashboard") {
  const router = createAppRouter(createMemoryHistory({ initialEntries: [path] }));
  const user = userEvent.setup();
  render(<App router={router} />);
  return { router, user };
}

describe("project discovery", () => {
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

  it("lists the discovered projects and filters them", async () => {
    mockDiscovery.projects = [
      project({ id: "1", name: "app" }),
      project({
        id: "2",
        name: "lab",
        provider: "gitlab",
        github: false,
        owner: "team",
        repo: "lab",
      }),
      project({
        id: "3",
        name: "site",
        kind: "project",
        provider: "",
        github: false,
        owner: "",
        repo: "",
      }),
      project({ id: "4", name: "old", status: "missing" }),
    ];
    const { user, container } = renderWithProviders(<DiscoveryView />);
    const list = await screen.findByRole("grid", { name: "Discovered projects" });
    expect(await within(list).findByText("site")).toBeInTheDocument();
    expect(within(list).getByText("Missing")).toBeInTheDocument();
    expect(screen.getByText("4 projects")).toBeInTheDocument();

    await user.click(screen.getByRole("radio", { name: "Without Git" }));
    expect(screen.getByText("1 project")).toBeInTheDocument();
    expect(within(list).queryByText("app")).not.toBeInTheDocument();
    await expectNoA11yViolations(container);
  });

  it("removes a project after confirmation", async () => {
    mockDiscovery.projects = [project({ id: "1", name: "app" })];
    const ignore = vi.spyOn(DiscoveryService, "IgnoreProject");
    const { user } = renderWithProviders(<DiscoveryView />);
    await user.click(await screen.findByRole("button", { name: "Actions for app" }));
    await user.click(await screen.findByRole("menuitem", { name: "Remove from NEXORA" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent("Later scans will not add it again.");
    expect(ignore).not.toHaveBeenCalled();
    await user.click(within(dialog).getByRole("button", { name: "Remove from NEXORA" }));
    await waitFor(() => {
      expect(ignore).toHaveBeenCalledWith("1");
    });
  });

  it("shows the live progress of a scan and controls it", async () => {
    // The generated type uses enums; the mock stores the plain JSON shape.
    mockDiscovery.status = { running: true, jobId: "job", jobState: "running", progress } as never;
    const pause = vi.spyOn(DiscoveryService, "Pause");
    const { user } = renderWithProviders(<DiscoveryView />);
    expect(
      await screen.findByText(
        "1,200 folders read · 3 repositories, 2 on GitHub · 1 project without Git",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("C:\\Users\\me\\code")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Pause the scan" }));
    expect(pause).toHaveBeenCalled();
  });

  it("lets the user exclude a drive", async () => {
    const include = vi.spyOn(DiscoveryService, "SetVolumeIncluded");
    const { user } = renderWithProviders(<DiscoveryView />);
    await user.click(screen.getByRole("tab", { name: "Drives" }));
    await user.click(await screen.findByRole("switch", { name: "C:\\ (System)" }));
    expect(include).toHaveBeenCalledWith("vol-c", false);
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

  it("runs the first-launch assistant and starts the scan", async () => {
    mockSettings["discovery.onboarded"] = false;
    const set = vi.spyOn(SettingsService, "Set");
    const start = vi.spyOn(DiscoveryService, "Start");
    const { user, router } = renderApp();
    const dialog = await screen.findByRole("dialog", { name: "Find your projects" });
    expect(
      within(dialog).getByRole("radio", { name: "Whole computer (recommended)" }),
    ).toBeChecked();
    expect(await within(dialog).findByRole("checkbox", { name: /C:\\/ })).toBeChecked();
    await user.click(within(dialog).getByRole("button", { name: "Start scanning" }));
    await waitFor(() => {
      expect(start).toHaveBeenCalled();
    });
    expect(set).toHaveBeenCalledWith(expect.objectContaining({ "discovery.onboarded": true }));
    await waitFor(() => {
      expect(router.state.location.pathname).toBe("/projects/discovery");
    });
    expect(screen.queryByRole("dialog", { name: "Find your projects" })).not.toBeInTheDocument();
  });

  it("adds a chosen folder in selected-folders mode", async () => {
    mockSettings["discovery.onboarded"] = false;
    mockDiscovery.pickedFolder = "D:\\work";
    const { user } = renderApp();
    const dialog = await screen.findByRole("dialog", { name: "Find your projects" });
    await user.click(within(dialog).getByRole("radio", { name: "Only the folders I choose" }));
    await user.click(within(dialog).getByRole("button", { name: "Add a folder" }));
    expect(await within(dialog).findByText("D:\\work")).toBeInTheDocument();
  });

  it("opens discovery from the status bar", async () => {
    const { user, router } = renderApp();
    const status = await screen.findByRole("contentinfo", { name: "Status bar" });
    await user.click(within(status).getByRole("link", { name: /Discovery idle/ }));
    await waitFor(() => {
      expect(router.state.location.pathname).toBe("/projects/discovery");
    });
  });
});
