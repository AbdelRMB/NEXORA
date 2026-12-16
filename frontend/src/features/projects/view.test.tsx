import { createMemoryHistory } from "@tanstack/react-router";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, describe, expect, it, vi } from "vitest";

import { App } from "@/app/App";
import { createAppRouter } from "@/app/router";
import { EditorSection } from "@/app/views/settings/EditorSettings";
import {
  mockProject,
  mockProjectData,
  mockProjects,
  mockSettings,
  ProjectsService,
} from "@/mocks/bindings";
import { initI18n } from "@/shared/i18n";
import { renderWithProviders } from "@/test/render";

import { useGoToProject } from "./GoToProject";
import { ProjectContext } from "./view/context";
import { ProjectSettingsTab } from "./view/SettingsTab";
import { useProjectTabs } from "./view/tab-store";

const ID = "0190a000-0000-7000-8000-000000000001";

function renderAt(path: string) {
  const router = createAppRouter(createMemoryHistory({ initialEntries: [path] }));
  render(<App router={router} />);
  return { router, user: userEvent.setup() };
}

describe("project view", () => {
  beforeAll(async () => {
    await initI18n("en");
  });

  it("shows the overview with the notes, the Git state and the activity", async () => {
    mockProjects.push(
      mockProject({
        id: ID,
        title: "nexora",
        name: "nexora",
        path: "C:\\code\\nexora",
        technologies: ["go", "node"],
      }),
    );
    mockProjectData.metadata[ID] = {
      displayName: "",
      description: "Developer control center",
      notes: "task dev",
      editor: "",
      color: "",
      icon: "",
    };
    mockProjectData.activity[ID] = [
      { id: "a1", kind: "terminal", params: { shell: "pwsh" }, occurredAt: Date.now() },
    ];
    renderAt(`/projects/${ID}`);
    expect(await screen.findByRole("heading", { level: 1, name: "nexora" })).toBeInTheDocument();
    expect(screen.getByText("Developer control center")).toBeInTheDocument();
    expect(screen.getByText("task dev")).toBeInTheDocument();
    expect(screen.getByText("Main language: Go")).toBeInTheDocument();
    expect(await screen.findByText("Terminal opened")).toBeInTheDocument();
    expect(screen.getByText("Tasks arrives in a next version.")).toBeInTheDocument();
  });

  it("opens the project in the editor and remembers the tab", async () => {
    mockProjects.push(mockProject({ id: ID, title: "nexora" }));
    const open = vi.spyOn(ProjectsService, "Open");
    const { user } = renderAt(`/projects/${ID}`);
    await user.click(await screen.findByRole("button", { name: "Open in the editor" }));
    expect(open).toHaveBeenCalledWith(ID, "editor");
    await user.click(screen.getByRole("link", { name: "Git" }));
    expect(await screen.findByRole("button", { name: "Fetch" })).toBeInTheDocument();
    expect(useProjectTabs.getState().tabs[ID]).toBe("git");
  });

  it("edits the metadata, the tags and the status", async () => {
    mockProjects.push(mockProject({ id: ID, title: "nexora", name: "nexora" }));
    mockProjectData.tags.push({ id: "t1", name: "work", color: "", projects: 0 });
    const update = vi.spyOn(ProjectsService, "Update");
    const setStatus = vi.spyOn(ProjectsService, "SetStatus");
    const setTag = vi.spyOn(ProjectsService, "SetTag");
    const project = await ProjectsService.Get(ID);
    // Outside the shell: jsdom has no layout, the panel separators would take the clicks.
    const { user } = renderWithProviders(
      <ProjectContext.Provider value={project}>
        <ProjectSettingsTab />
      </ProjectContext.Provider>,
    );
    fireEvent.change(screen.getByRole("textbox", { name: "Display name" }), {
      target: { value: "NEXORA app" },
    });
    fireEvent.change(screen.getByRole("textbox", { name: "Short notes" }), {
      target: { value: "pnpm dev" },
    });
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => {
      expect(update).toHaveBeenCalledWith(
        ID,
        expect.objectContaining({ displayName: "NEXORA app", notes: "pnpm dev" }),
      );
    });

    await user.click(screen.getByRole("button", { name: "Add a tag" }));
    await user.click(await screen.findByRole("menuitem", { name: "work" }));
    await waitFor(() => {
      expect(setTag).toHaveBeenCalledWith([ID], "t1", true);
    });

    await user.click(screen.getByRole("radio", { name: "Archived" }));
    await waitFor(() => {
      expect(setStatus).toHaveBeenCalledWith([ID], "archived");
    });
  });

  it("goes to a project with Ctrl+P", async () => {
    mockProjects.push(
      mockProject({ id: ID, title: "nexora" }),
      mockProject({ id: "other", title: "website" }),
    );
    const { router } = renderAt("/dashboard");
    await screen.findAllByRole("heading", { level: 1 });
    act(() => {
      useGoToProject.getState().setOpen(true);
    });
    const dialog = await screen.findByRole("dialog", { name: "Go to a project" });
    fireEvent.change(within(dialog).getByRole("combobox"), { target: { value: "nxr" } });
    fireEvent.click(await within(dialog).findByRole("option", { name: /nexora/ }));
    await waitFor(() => {
      expect(router.state.location.pathname).toBe(`/projects/${ID}`);
    });
  });
});

describe("settings for projects", () => {
  beforeAll(async () => {
    await initI18n("en");
  });

  it("chooses the default editor and keeps the placeholders of the command line", async () => {
    const { user } = renderWithProviders(<EditorSection />);
    expect(await screen.findByText(/\{path\} is the project folder/)).toBeInTheDocument();
    await user.click(await screen.findByRole("combobox", { name: "Default editor" }));
    await user.click(await screen.findByRole("option", { name: "GoLand" }));
    await waitFor(() => {
      expect(mockSettings["editor.default"]).toBe("jetbrains:goland");
    });
  });

  it("renames, merges and deletes tags", async () => {
    mockProjectData.tags.push(
      { id: "t1", name: "work", color: "", projects: 0 },
      { id: "t2", name: "job", color: "", projects: 0 },
    );
    mockProjects.push(mockProject({ id: "p", tags: [{ id: "t2", name: "job", color: "" }] }));
    const merge = vi.spyOn(ProjectsService, "MergeTags");
    const { user } = renderAt("/settings/projects");
    await user.click(await screen.findByRole("button", { name: "Edit work" }));
    const edit = await screen.findByRole("dialog", { name: "Edit the tag work" });
    fireEvent.change(within(edit).getByRole("textbox", { name: "Name" }), {
      target: { value: "client" },
    });
    await user.click(within(edit).getByRole("button", { name: "Save" }));
    expect(await screen.findByText("client")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Merge job into another tag" }));
    const dialog = await screen.findByRole("dialog", { name: "Merge job" });
    await user.click(within(dialog).getByRole("button", { name: "Merge" }));
    await waitFor(() => {
      expect(merge).toHaveBeenCalledWith("t2", "t1");
    });

    await user.click(await screen.findByRole("button", { name: "Delete client" }));
    const confirm = await screen.findByRole("alertdialog");
    await user.click(within(confirm).getByRole("button", { name: "Delete" }));
    expect(
      await screen.findByText("No tag yet. Add tags from the menu of a project."),
    ).toBeInTheDocument();
  });
});
