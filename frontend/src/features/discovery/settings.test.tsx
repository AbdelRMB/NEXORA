import { createMemoryHistory } from "@tanstack/react-router";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, describe, expect, it, vi } from "vitest";

import { App } from "@/app/App";
import { createAppRouter } from "@/app/router";
import { DiscoveryService, mockDiscovery, mockProjects, mockSettings } from "@/mocks/bindings";
import { initI18n } from "@/shared/i18n";
import { expectNoA11yViolations } from "@/test/render";

async function renderPage() {
  const router = createAppRouter(createMemoryHistory({ initialEntries: ["/settings/projects"] }));
  const result = render(<App router={router} />);
  await screen.findByRole("heading", { name: "Exclusions" });
  return { ...result, user: userEvent.setup() };
}

describe("settings › projects", () => {
  beforeAll(async () => {
    await initI18n("en");
  });

  it("adds, tests and removes an exclusion of the user", async () => {
    const add = vi.spyOn(DiscoveryService, "AddExclusion");
    const { user } = await renderPage();
    expect(screen.getByText("You have not excluded anything yet.")).toBeInTheDocument();
    // jsdom has no layout: the panel separators take the focus on click, so
    // the fields are filled directly.
    fireEvent.change(screen.getByRole("textbox", { name: "Folder or pattern" }), {
      target: { value: "backup" },
    });
    await user.click(screen.getByRole("button", { name: "Add" }));
    await waitFor(() => {
      expect(add).toHaveBeenCalledWith("name", "backup", "");
    });
    expect(
      await screen.findByText("backup", { selector: "[data-selectable]" }),
    ).toBeInTheDocument();

    // An invalid name is refused with a message.
    fireEvent.change(screen.getByRole("textbox", { name: "Folder or pattern" }), {
      target: { value: "a/b" },
    });
    await user.click(screen.getByRole("button", { name: "Add" }));
    expect(await screen.findByText("The request contains an invalid value.")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Remove the exclusion backup" }));
    expect(await screen.findByText("You have not excluded anything yet.")).toBeInTheDocument();
  });

  it("tells whether a folder would be skipped", async () => {
    vi.spyOn(DiscoveryService, "TestExclusion").mockResolvedValue({
      excluded: true,
      rule: mockDiscovery.exclusions[1] ?? null,
    });
    const { user } = await renderPage();
    fireEvent.change(screen.getByRole("textbox", { name: "Would this folder be skipped?" }), {
      target: { value: "C:\\code\\app\\node_modules" },
    });
    await user.click(screen.getByRole("button", { name: "Check" }));
    expect(await screen.findByText("Skipped: Folder name “node_modules”.")).toBeInTheDocument();
  });

  it("asks before switching a system exclusion off", async () => {
    const toggle = vi.spyOn(DiscoveryService, "SetDefaultExclusion");
    const { user } = await renderPage();
    await user.click(await screen.findByRole("button", { name: /3 built-in exclusions/ }));
    await user.click(screen.getByRole("switch", { name: "Apply node_modules" }));
    await waitFor(() => {
      expect(toggle).toHaveBeenCalledWith("name", "node_modules", false);
    });
    await user.click(screen.getByRole("switch", { name: "Apply C:\\Windows" }));
    const dialog = await screen.findByRole("alertdialog", {
      name: "Search inside a system folder?",
    });
    fireEvent.click(within(dialog).getByRole("button", { name: "Search inside" }));
    await waitFor(() => {
      expect(toggle).toHaveBeenLastCalledWith("path", "C:\\Windows", false);
    });
  });

  it("searches one drive now", async () => {
    const { user } = await renderPage();
    await user.click(await screen.findByRole("button", { name: "Search C:\\ now" }));
    await waitFor(() => {
      expect(mockDiscovery.scanned).toEqual(["C:\\"]);
    });
  });

  it("shows a hidden project again", async () => {
    mockDiscovery.ignored.push({
      key: "c:\\code\\old",
      path: "C:\\code\\old",
      reason: "removed_by_user",
      createdAt: 1,
    });
    const { user } = await renderPage();
    await user.click(await screen.findByRole("button", { name: "Show again" }));
    expect(await screen.findByText("The project is back in the list")).toBeInTheDocument();
    expect(mockProjects.some((p) => p.path === "C:\\code\\old")).toBe(true);
    expect(await screen.findByText("No hidden project.")).toBeInTheDocument();
  });

  it("saves the background work settings and has no accessibility violation", async () => {
    const { container } = await renderPage();
    const interval = screen.getByRole("spinbutton", {
      name: "Check the known projects every (minutes)",
    });
    fireEvent.change(interval, { target: { value: "30" } });
    await waitFor(() => {
      expect(mockSettings["discovery.verifyInterval"]).toBe(30);
    });
    fireEvent.click(screen.getByRole("switch", { name: "Pause a search on battery" }));
    await waitFor(() => {
      expect(mockSettings["discovery.pauseOnBattery"]).toBe(false);
    });
    await expectNoA11yViolations(container);
  });
});
