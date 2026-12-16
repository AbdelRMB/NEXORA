import { createMemoryHistory } from "@tanstack/react-router";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, describe, expect, it, vi } from "vitest";

import { App } from "@/app/App";
import { useShellDialog, useSidebar } from "@/app/layout/layout-store";
import { createAppRouter } from "@/app/router";
import { usePalette } from "@/features/search";
import { JobsService, mockAppInfo, mockJobs, mockProject, mockProjects } from "@/mocks/bindings";
import { initI18n } from "@/shared/i18n";
import { AppError } from "@/shared/lib/errors";
import { ipc } from "@/shared/lib/ipc";
import { makeJob } from "@/test/factories";
import { expectNoA11yViolations } from "@/test/render";

function renderApp(path = "/dashboard") {
  const router = createAppRouter(createMemoryHistory({ initialEntries: [path] }));
  const user = userEvent.setup();
  const result = render(<App router={router} />);
  return { ...result, router, user };
}

describe("App shell", () => {
  beforeAll(async () => {
    await initI18n("en");
  });

  it("shows the application version obtained from the backend", async () => {
    renderApp();
    // The first render of the file loads every route: slower under load.
    expect(
      await screen.findByText(mockAppInfo.version, undefined, { timeout: 5000 }),
    ).toBeInTheDocument();
  });

  it("shows an error with a retry action when the backend call fails", async () => {
    vi.spyOn(ipc.app, "info").mockRejectedValue(new AppError("UNKNOWN"));
    renderApp();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("An unexpected error occurred.");
    expect(within(alert).getByRole("button", { name: "Retry" })).toBeInTheDocument();
  });

  it("navigates with the sidebar and updates the breadcrumb", async () => {
    const { user, router } = renderApp();
    const nav = await screen.findByRole("navigation", { name: "Main navigation" });
    await user.click(within(nav).getByRole("link", { name: "Notes" }));
    await waitFor(() => {
      expect(router.state.location.pathname).toBe("/notes");
    });
    expect(screen.getByRole("heading", { level: 1, name: "Notes" })).toBeInTheDocument();
    expect(screen.getByText("Notes is not available yet")).toBeInTheDocument();
    expect(localStorage.getItem("nexora.lastRoute")).toBe("/notes");
  });

  it("restores the last route", async () => {
    localStorage.setItem("nexora.lastRoute", "/settings/appearance");
    const { router } = renderApp("/");
    await waitFor(() => {
      expect(router.state.location.pathname).toBe("/settings/appearance");
    });
  });

  it("supports nested project routes", async () => {
    mockProjects.push(mockProject({ id: "nexora", title: "nexora" }));
    renderApp("/projects/nexora/git");
    expect(await screen.findByRole("link", { name: "Git", current: "page" })).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Fetch" })).toBeInTheDocument();
  });

  it("opens the command palette with Ctrl+K and runs a command", async () => {
    const { user, router } = renderApp();
    await screen.findByRole("navigation", { name: "Main navigation" });
    await user.keyboard("{Control>}k{/Control}");
    const input = await screen.findByPlaceholderText("Type a command…");
    await user.type(input, "Tasks");
    await user.keyboard("{Enter}");
    await waitFor(() => {
      expect(router.state.location.pathname).toBe("/tasks");
    });
    expect(usePalette.getState().open).toBe(false);
  });

  it("lists the shortcuts with Ctrl+/", async () => {
    const { user } = renderApp();
    await screen.findByRole("navigation", { name: "Main navigation" });
    await user.keyboard("{Control>}/{/Control}");
    const dialog = await screen.findByRole("dialog", { name: "Keyboard shortcuts" });
    expect(within(dialog).getByText("Open command palette")).toBeInTheDocument();
    act(() => {
      useShellDialog.getState().setOpen(null);
    });
  });

  it("hides the entries turned off in the sidebar settings", async () => {
    renderApp();
    const nav = await screen.findByRole("navigation", { name: "Main navigation" });
    act(() => {
      useSidebar.getState().setHidden("notes", true);
    });
    expect(within(nav).queryByRole("link", { name: "Notes" })).not.toBeInTheDocument();
    act(() => {
      useSidebar.getState().reset();
    });
  });

  it("lists the background jobs in the status bar and controls them", async () => {
    mockJobs.push(makeJob({ id: "j1", done: 2, total: 4 }));
    const pause = vi.spyOn(JobsService, "Pause");
    const cancel = vi.spyOn(JobsService, "Cancel");
    const { user } = renderApp();
    await user.click(await screen.findByRole("button", { name: "1 background task" }));
    const panel = await screen.findByRole("dialog", { name: "Background tasks" });
    expect(within(panel).getByText("Running")).toBeInTheDocument();
    expect(within(panel).getByRole("progressbar")).toHaveAttribute("aria-valuenow", "2");
    await user.click(within(panel).getByRole("button", { name: "Pause" }));
    expect(pause).toHaveBeenCalledWith("j1");
    await user.click(within(panel).getByRole("button", { name: "Cancel" }));
    expect(cancel).toHaveBeenCalledWith("j1");
  });

  it("has no accessibility violation", async () => {
    const { container } = renderApp();
    await screen.findByText(mockAppInfo.version);
    await expectNoA11yViolations(container);
  });
});
