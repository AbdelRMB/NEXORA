import {
  createMemoryHistory,
  createRootRoute,
  createRoute,
  createRouter,
  RouterProvider,
} from "@tanstack/react-router";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import type { ReactElement } from "react";
import { afterAll, beforeAll, describe, expect, it } from "vitest";

import { BranchPicker } from "@/features/git";
import {
  mockDiscovery,
  mockEntry,
  mockGitHub,
  mockGitHubAccount,
  mockGitHubRepo,
  mockRepo,
  mockTerminal,
} from "@/mocks/bindings";
import { initI18n } from "@/shared/i18n";
import { renderWithProviders } from "@/test/render";

import { ConnectDialog } from "./auth/ConnectDialog";
import { coAuthorLines } from "./commit/GitHubCommitExtras";
import { CloneDialog, nameFromURL } from "./dialogs/CloneDialog";
import { ExternalLinkDialog, isGitHubURL } from "./ExternalLink";
import { CurrentRepository, primaryAction } from "./page/CurrentRepository";
import { filterRepos, RepositoriesTable } from "./page/RepositoriesTable";
import { ProjectGitHubTab } from "./project/ProjectGitHubTab";
import { GitHubAccountPanel } from "./settings/GitHubSettingsPanel";

const ID = "0190a000-0000-7000-8000-000000000001";
const calls = (method: string) =>
  mockGitHub.calls.filter((c) => c.method === method).map((c) => c.args);
const gitCalls = (method: string) =>
  mockRepo.calls.filter((c) => c.method === method).map((c) => c.args);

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

/** Renders inside a router (links, navigation) with the shell dialogs. */
function renderRouted(ui: ReactElement) {
  const root = createRootRoute();
  const index = createRoute({
    getParentRoute: () => root,
    path: "/",
    component: () => (
      <>
        {ui}
        <ConnectDialog />
        <ExternalLinkDialog />
        <BranchPicker />
      </>
    ),
  });
  const other = createRoute({ getParentRoute: () => root, path: "$", component: () => null });
  const router = createRouter({
    routeTree: root.addChildren([index, other]),
    history: createMemoryHistory({ initialEntries: ["/"] }),
  });
  return { router, ...renderWithProviders(<RouterProvider router={router} />) };
}

describe("GitHub account", () => {
  it("connects with a token, shows the permissions and disconnects", async () => {
    mockGitHub.deviceFlow = false;
    const { user } = renderRouted(<GitHubAccountPanel />);
    await user.click(await screen.findByRole("button", { name: "Connect to GitHub" }));
    const dialog = await screen.findByRole("dialog", { name: "Connect to GitHub" });
    const field = within(dialog).getByLabelText("Personal access token");
    expect(field).toHaveAttribute("type", "password");
    fireEvent.change(field, { target: { value: "wrong" } });
    await user.click(within(dialog).getByRole("button", { name: "Check and connect" }));
    expect(await within(dialog).findByText(/GitHub refused this token/)).toBeInTheDocument();
    // The token is never recorded by the mock either.
    expect(calls("LoginWithToken")).toEqual([["***"]]);
    fireEvent.change(field, { target: { value: "ghp-valid" } });
    await user.click(within(dialog).getByRole("button", { name: "Check and connect" }));
    expect(await screen.findByText("@ada · personal access token")).toBeInTheDocument();
    expect(screen.getByText("repo")).toBeInTheDocument();
    expect(screen.getByText(/4,800 of 5,000 requests left/)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Disconnect" }));
    const confirm = await screen.findByRole("alertdialog", { name: "Disconnect from GitHub?" });
    await user.click(within(confirm).getByRole("button", { name: "Disconnect" }));
    await waitFor(() => {
      expect(calls("Logout")).toHaveLength(1);
    });
    // The revocation page is proposed, behind a confirmation.
    const open = await screen.findByRole("alertdialog", { name: "Open in your browser?" });
    expect(open).toHaveTextContent("https://github.com/settings/applications");
  });

  it("connects through the device flow", async () => {
    const { user } = renderRouted(<GitHubAccountPanel />);
    await user.click(await screen.findByRole("button", { name: "Connect to GitHub" }));
    const dialog = await screen.findByRole("dialog", { name: "Connect to GitHub" });
    await user.click(within(dialog).getByRole("button", { name: "Get a code" }));
    await waitFor(() => {
      expect(calls("DeviceWait")).toEqual([["device-1"]]);
    });
    expect(await screen.findByText("@ada · browser")).toBeInTheDocument();
  });
});

describe("GitHub repositories", () => {
  it("filters the repositories and opens GitHub only after a confirmation", async () => {
    mockGitHub.account = mockGitHubAccount();
    mockGitHub.repos = [
      mockGitHubRepo(),
      mockGitHubRepo({
        projectId: "b",
        fullName: "me/site",
        title: "site",
        sync: "BEHIND",
        behind: 3,
      }),
      mockGitHubRepo({
        projectId: "c",
        fullName: "me/gone",
        title: "gone",
        level: 4,
        access: "not_found",
        sync: "UNKNOWN",
      }),
    ];
    mockGitHub.localOnly = 2;
    renderRouted(<RepositoriesTable onOpenRepository={() => undefined} />);
    const grid = await screen.findByRole("grid", { name: "GitHub repositories" });
    expect(await within(grid).findByText("me/site")).toBeInTheDocument();
    expect(screen.getByText(/2 Git repositories without a GitHub remote/)).toBeInTheDocument();
    expect(within(grid).getByText("Not found")).toBeInTheDocument();
    expect(
      within(grid).getAllByText("Verified on GitHub", { exact: false }).length,
    ).toBeGreaterThan(0);

    const [actions] = within(grid).getAllByRole("button", { name: "Actions of me/nexora" });
    if (!actions) throw new Error("no actions");
    fireEvent.pointerDown(actions, { button: 0, ctrlKey: false });
    fireEvent.click(await screen.findByRole("menuitem", { name: "Show on GitHub" }));
    const confirm = await screen.findByRole("alertdialog", { name: "Open in your browser?" });
    fireEvent.click(within(confirm).getByRole("button", { name: "Open" }));
    await waitFor(() => {
      expect(mockTerminal.openedLinks).toEqual(["https://github.com/me/nexora"]);
    });
  });

  it("asks to connect when no account is connected", async () => {
    mockGitHub.repos = [mockGitHubRepo({ level: 2, sync: "UNKNOWN", syncSource: "fetch" })];
    renderRouted(<RepositoriesTable onOpenRepository={() => undefined} />);
    expect(
      await screen.findByText(/Not connected: the repositories come from their remotes/),
    ).toBeInTheDocument();
    expect((await screen.findAllByText("Not verified")).length).toBeGreaterThan(0);
  });

  it("filters, picks the next action and validates links", () => {
    const repos = [
      mockGitHubRepo({ projectId: "a" }),
      mockGitHubRepo({ projectId: "b", sync: "DIVERGED", ahead: 1, behind: 1, changes: 2 }),
      mockGitHubRepo({ projectId: "c", fork: true, clones: 2, visibility: "private" }),
    ];
    expect(filterRepos(repos, "diverged", "").map((r) => r.projectId)).toEqual(["b"]);
    expect(filterRepos(repos, "changes", "").map((r) => r.projectId)).toEqual(["b"]);
    expect(filterRepos(repos, "clones", "").map((r) => r.projectId)).toEqual(["c"]);
    expect(filterRepos(repos, "private", "").map((r) => r.projectId)).toEqual(["c"]);
    expect(primaryAction("", 0, 0)).toBe("publish");
    expect(primaryAction("origin/main", 2, 1)).toBe("pull");
    expect(primaryAction("origin/main", 2, 0)).toBe("push");
    expect(primaryAction("origin/main", 0, 0)).toBe("fetch");
    expect(isGitHubURL("https://github.com/a/b")).toBe(true);
    expect(isGitHubURL("http://github.com/a/b")).toBe(false);
    expect(isGitHubURL("https://evil.example/github.com")).toBe(false);
    expect(nameFromURL("git@github.com:me/app.git")).toBe("app");
    expect(nameFromURL("https://github.com/me/app/")).toBe("app");
    expect(
      coAuthorLines([{ login: "grace", email: "9+grace@users.noreply.github.com" }])[0],
    ).toMatch(/^Co-authored-by: grace <9\+grace@users\.noreply\.github\.com>$/);
  });

  it("shows the GitHub Desktop view with its one action button", async () => {
    mockRepo.ahead = 2;
    const repos = [mockGitHubRepo({ projectId: ID })];
    const { user } = renderRouted(
      <CurrentRepository repos={repos} projectId={ID} onProjectChange={() => undefined} />,
    );
    await user.click(await screen.findByRole("button", { name: "Push 2 commits" }));
    await waitFor(() => {
      expect(gitCalls("Push")).toHaveLength(1);
    });
  });

  it("clones a URL into a chosen folder", async () => {
    mockDiscovery.pickedFolder = "D:\\code";
    const { user } = renderRouted(<CloneDialog open onOpenChange={() => undefined} />);
    const dialog = await screen.findByRole("dialog", { name: "Clone a repository" });
    fireEvent.change(within(dialog).getByRole("textbox", { name: "Repository URL" }), {
      target: { value: "https://github.com/me/app.git" },
    });
    await user.click(within(dialog).getByRole("button", { name: "Choose…" }));
    expect(await within(dialog).findByText("D:\\code")).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Folder name" })).toHaveValue("app");
    await user.click(within(dialog).getByRole("button", { name: "Clone" }));
    await waitFor(() => {
      expect(calls("Clone")).toEqual([["https://github.com/me/app.git", "D:\\code", "app"]]);
    });
  });
});

describe("GitHub tab of a project", () => {
  it("publishes a project that is not on GitHub", async () => {
    mockGitHub.account = mockGitHubAccount();
    const { user } = renderRouted(<ProjectGitHubTab projectId={ID} title="my app" />);
    await user.click(await screen.findByRole("button", { name: "Publish" }));
    const dialog = await screen.findByRole("dialog", { name: "Publish on GitHub" });
    expect(within(dialog).getByRole("textbox", { name: "Name" })).toHaveValue("my-app");
    await user.click(within(dialog).getByRole("button", { name: "Publish" }));
    await waitFor(() => {
      expect(calls("Publish")).toEqual([
        [ID, { name: "my-app", description: "", org: "", private: true }],
      ]);
    });
  });

  it("updates the remote of a renamed repository after a confirmation", async () => {
    mockGitHub.account = mockGitHubAccount();
    mockGitHub.repos = [mockGitHubRepo({ projectId: ID, renamedTo: "acme/nexora" })];
    const { user } = renderRouted(<ProjectGitHubTab projectId={ID} title="nexora" />);
    expect(await screen.findByText(/it is now acme\/nexora/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Update the remote" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Update the remote URL?" });
    await user.click(within(dialog).getByRole("button", { name: "Update the remote" }));
    await waitFor(() => {
      expect(calls("UpdateRemoteURL")).toEqual([[ID]]);
    });
  });
});

describe("GitHub Desktop parity in the Git view", () => {
  it("offers to leave or bring local changes when switching branch", async () => {
    mockRepo.entries = [mockEntry("main.go")];
    const [main] = mockRepo.branches;
    if (!main) throw new Error("no branch");
    mockRepo.branches.push({ ...main, name: "topic", current: false });
    const { user } = renderRouted(
      <CurrentRepository
        repos={[mockGitHubRepo({ projectId: ID })]}
        projectId={ID}
        onProjectChange={() => undefined}
      />,
    );
    await user.click(await screen.findByRole("tab", { name: "Branches" }));
    const [actions] = await screen.findAllByRole("button", { name: "Actions of topic" });
    if (!actions) throw new Error("no actions");
    await user.click(actions);
    await user.click(await screen.findByRole("menuitem", { name: "Checkout" }));
    const dialog = await screen.findByRole("dialog", { name: "You have local changes" });
    await user.click(within(dialog).getByRole("button", { name: "Leave them on main" }));
    await waitFor(() => {
      expect(gitCalls("Switch").at(-1)).toEqual([ID, "topic", false, true]);
    });
  });

  it("resolves a conflict and continues the merge", async () => {
    mockRepo.operation = "merge";
    mockRepo.entries = [mockEntry("a.go", "conflict")];
    const { user } = renderRouted(
      <CurrentRepository
        repos={[mockGitHubRepo({ projectId: ID })]}
        projectId={ID}
        onProjectChange={() => undefined}
      />,
    );
    expect(await screen.findByText(/1 file still in conflict/)).toBeInTheDocument();
    const row = await screen.findByRole("option", { name: /a\.go/ });
    fireEvent.contextMenu(row);
    await user.click(await screen.findByRole("menuitem", { name: "Keep their version" }));
    await waitFor(() => {
      expect(gitCalls("ResolveConflict")).toEqual([[ID, "a.go", "theirs"]]);
    });
    await user.click(await screen.findByRole("button", { name: "Continue" }));
    await waitFor(() => {
      expect(gitCalls("ContinueOperation")).toEqual([[ID, false]]);
    });
  });

  it("ignores an extension, undoes the last commit and cherry-picks", async () => {
    mockRepo.entries = [mockEntry("debug.log", "untracked")];
    mockRepo.upstream = "";
    const { user } = renderRouted(
      <CurrentRepository
        repos={[mockGitHubRepo({ projectId: ID })]}
        projectId={ID}
        onProjectChange={() => undefined}
      />,
    );
    fireEvent.contextMenu(await screen.findByRole("option", { name: /debug\.log/ }));
    await user.click(await screen.findByRole("menuitem", { name: "Ignore every *.log file" }));
    await waitFor(() => {
      expect(gitCalls("Ignore")).toEqual([[ID, "*.log"]]);
    });

    await user.click(await screen.findByRole("button", { name: "Undo" }));
    const undo = await screen.findByRole("alertdialog", { name: "Undo the last commit?" });
    await user.click(within(undo).getByRole("button", { name: "Undo" }));
    await waitFor(() => {
      expect(gitCalls("UndoCommit")).toEqual([[ID]]);
    });

    await user.click(screen.getByRole("tab", { name: "History" }));
    const [actions] = await screen.findAllByRole("button", { name: /^Actions of [0-9a]{7}$/ });
    if (!actions) throw new Error("no actions");
    await user.click(actions);
    await user.click(
      await screen.findByRole("menuitem", { name: "Cherry-pick on the current branch" }),
    );
    const dialog = await screen.findByRole("alertdialog", { name: /^Cherry-pick/ });
    await user.click(
      within(dialog).getByRole("button", { name: "Cherry-pick on the current branch" }),
    );
    await waitFor(() => {
      expect(gitCalls("CherryPick")).toHaveLength(1);
    });
    act(() => undefined);
  });
});
