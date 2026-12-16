import {
  createMemoryHistory,
  createRootRoute,
  createRoute,
  createRouter,
  RouterProvider,
} from "@tanstack/react-router";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterAll, beforeAll, describe, expect, it } from "vitest";

import { mockEntry, mockProject, mockProjects, mockRepo } from "@/mocks/bindings";
import { initI18n } from "@/shared/i18n";
import { renderWithProviders } from "@/test/render";

import { AllRepositories, filterRepositories, repositories } from "./AllRepositories";
import { BranchPicker, useBranchPicker } from "./branches/BranchPicker";
import { useCommitDrafts } from "./drafts";
import { GitView } from "./GitView";

const ID = "0190a000-0000-7000-8000-000000000001";

// jsdom has no layout: give elements a height so the virtualised lists
// render their rows.
const clientHeight = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "clientHeight");
beforeAll(() => {
  Object.defineProperty(HTMLElement.prototype, "clientHeight", {
    configurable: true,
    get: () => 480,
  });
});
afterAll(() => {
  if (clientHeight) Object.defineProperty(HTMLElement.prototype, "clientHeight", clientHeight);
});

function firstBranch() {
  const [first] = mockRepo.branches;
  if (!first) throw new Error("no branch");
  return first;
}

const calls = (method: string) =>
  mockRepo.calls.filter((c) => c.method === method).map((c) => c.args);

function renderGit() {
  return renderWithProviders(
    <>
      <GitView projectId={ID} />
      <BranchPicker />
    </>,
  );
}

describe("Git view", () => {
  beforeAll(async () => {
    await initI18n("en");
  });

  it("lists the changes by section and stages with Space", async () => {
    mockRepo.entries = [
      mockEntry("src/app.go", "staged"),
      mockEntry("README.md"),
      mockEntry("notes.txt", "untracked"),
    ];
    const { user } = renderGit();
    const list = await screen.findByRole("listbox", { name: "Changed files" });
    expect(within(list).getByRole("region", { name: "Staged" })).toHaveTextContent("app.go");
    expect(within(list).getByRole("region", { name: "Untracked" })).toHaveTextContent("notes.txt");
    const readme = within(list).getByRole("option", { name: /README\.md/ });
    await user.click(readme);
    // The diff of the selected file.
    expect(await screen.findByRole("table", { name: "Changes of README.md" })).toHaveTextContent(
      "const a = 2",
    );
    readme.focus();
    await user.keyboard(" ");
    await waitFor(() => {
      expect(calls("Stage")).toEqual([[ID, ["README.md"]]]);
    });
  });

  it("asks before discarding and sends untracked files to the recycle bin", async () => {
    mockRepo.entries = [mockEntry("a.go"), mockEntry("tmp.log", "untracked")];
    const { user } = renderGit();
    const list = await screen.findByRole("listbox", { name: "Changed files" });
    await user.click(within(list).getByRole("option", { name: /a\.go/ }));
    fireEvent.click(within(list).getByRole("option", { name: /tmp\.log/ }), { ctrlKey: true });
    fireEvent.keyDown(within(list).getByRole("option", { name: /tmp\.log/ }), { key: "Delete" });
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent("tmp.log: moved to the recycle bin");
    await user.click(within(dialog).getByRole("button", { name: "Discard" }));
    await waitFor(() => {
      expect(calls("Discard").at(-1)).toEqual([ID, ["a.go"], ["tmp.log"], false]);
    });
  });

  it("commits with Ctrl+Enter, keeps the draft and confirms on a protected branch", async () => {
    mockRepo.entries = [mockEntry("main.go", "staged")];
    renderGit();
    const title = await screen.findByRole("textbox", { name: "Commit title" });
    fireEvent.change(title, { target: { value: "Fix the parser" } });
    expect(screen.getByText("14/50")).toBeInTheDocument();
    expect(useCommitDrafts.getState().drafts[ID]?.title).toBe("Fix the parser");
    fireEvent.keyDown(title, { key: "Enter", ctrlKey: true });
    // "main" is protected.
    const dialog = await screen.findByRole("alertdialog", { name: "Commit anyway?" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Commit" }));
    await waitFor(() => {
      expect(calls("Commit")).toEqual([[ID, "Fix the parser", false]]);
    });
    await waitFor(() => {
      expect(useCommitDrafts.getState().drafts[ID]).toBeUndefined();
    });
  });

  it("shows what a refusing hook printed", async () => {
    mockRepo.entries = [mockEntry("main.go", "staged")];
    mockRepo.branch = "topic";
    mockRepo.failures.Commit = {
      code: "GIT_FAILED",
      params: { output: "pre-commit: lint failed\nmain.go:3: unused" },
    };
    renderGit();
    const title = await screen.findByRole("textbox", { name: "Commit title" });
    fireEvent.change(title, { target: { value: "Broken" } });
    fireEvent.keyDown(title, { key: "Enter", ctrlKey: true });
    expect(await screen.findByText("What git printed:")).toBeInTheDocument();
    expect(screen.getByText(/main\.go:3: unused/)).toBeInTheDocument();
  });

  it("asks for the identity when git does not know it", async () => {
    mockRepo.identity = { name: "", email: "" };
    mockRepo.entries = [mockEntry("main.go", "staged")];
    const { user } = renderGit();
    expect(await screen.findByText(/Git does not know your name/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Set them" }));
    const dialog = await screen.findByRole("dialog", { name: "Git identity" });
    fireEvent.change(within(dialog).getByRole("textbox", { name: "Name" }), {
      target: { value: "Ada" },
    });
    fireEvent.change(within(dialog).getByRole("textbox", { name: "E-mail address" }), {
      target: { value: "ada@x.org" },
    });
    await user.click(within(dialog).getByRole("button", { name: "Save" }));
    await waitFor(() => {
      expect(calls("SetIdentity")).toEqual([[ID, "Ada", "ada@x.org", true]]);
    });
  });

  it("publishes a new branch, explains a rejected push and guards the force push", async () => {
    mockRepo.upstream = "";
    const { user } = renderGit();
    await user.click(await screen.findByRole("button", { name: "Publish" }));
    const publish = await screen.findByRole("alertdialog", { name: "Publish main?" });
    await user.click(within(publish).getByRole("button", { name: "Publish" }));
    await waitFor(() => {
      expect(calls("Push").at(-1)?.[1]).toMatchObject({ setUpstream: true, remote: "origin" });
    });

    mockRepo.failures.Push = { code: "GIT_NON_FAST_FORWARD" };
    await user.click(await screen.findByRole("button", { name: "Push" }));
    const rejected = await screen.findByRole("alertdialog", { name: "Push rejected" });
    await user.click(within(rejected).getByRole("button", { name: "Pull, then push" }));
    await waitFor(() => {
      expect(calls("Pull")).toHaveLength(1);
    });

    await user.click(screen.getByRole("button", { name: "Push options" }));
    await user.click(await screen.findByRole("menuitem", { name: "Force push…" }));
    const force = await screen.findByRole("alertdialog", { name: "Force push main?" });
    const confirm = within(force).getByRole("button", { name: "Force push" });
    expect(confirm).toBeDisabled();
    fireEvent.change(within(force).getByRole("textbox"), { target: { value: "main" } });
    await user.click(confirm);
    await waitFor(() => {
      expect(calls("Push").at(-1)?.[1]).toMatchObject({ forceWithLease: true });
    });
  });

  it("proposes an automatic stash to pull over local changes", async () => {
    mockRepo.behind = 2;
    mockRepo.entries = [mockEntry("main.go")];
    const { user } = renderGit();
    await user.click(await screen.findByRole("button", { name: /^Pull/ }));
    const dialog = await screen.findByRole("alertdialog", { name: "You have local changes" });
    await user.click(within(dialog).getByRole("button", { name: "Stash, pull and restore" }));
    await waitFor(() => {
      expect(calls("Pull")).toEqual([[ID, true]]);
    });
  });

  it("deletes an unmerged branch only after a danger confirmation", async () => {
    mockRepo.branches.push({
      ...firstBranch(),
      name: "topic",
      current: false,
      upstream: "",
    });
    const { user } = renderGit();
    await user.click(await screen.findByRole("tab", { name: "Branches" }));
    mockRepo.failures.DeleteBranch = {
      code: "GIT_BRANCH_NOT_MERGED",
      params: { branch: "topic", commits: "3" },
    };
    const [actions] = await screen.findAllByRole("button", { name: "Actions of topic" });
    if (!actions) throw new Error("no actions");
    await user.click(actions);
    await user.click(await screen.findByRole("menuitem", { name: "Delete…" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Delete topic?" });
    expect(dialog).toHaveTextContent("3 commits of this branch exist nowhere else");
    fireEvent.change(within(dialog).getByRole("textbox"), { target: { value: "topic" } });
    await user.click(within(dialog).getByRole("button", { name: "Delete anyway" }));
    await waitFor(() => {
      expect(calls("DeleteBranch")).toEqual([
        [ID, "topic", false],
        [ID, "topic", true],
      ]);
    });
  });

  it("switches branch with the picker and stashes when changes are in the way", async () => {
    mockRepo.branches.push({ ...firstBranch(), name: "feature/login", current: false });
    const { user } = renderGit();
    await screen.findByRole("button", { name: "Fetch" });
    act(() => {
      useBranchPicker.getState().show(ID);
    });
    const picker = await screen.findByRole("dialog", { name: "Switch branch" });
    fireEvent.change(within(picker).getByRole("combobox"), { target: { value: "login" } });
    mockRepo.failures.Switch = { code: "GIT_DIRTY" };
    fireEvent.click(await within(picker).findByRole("option", { name: /feature\/login/ }));
    const dirty = await screen.findByRole("alertdialog", { name: "Local changes are in the way" });
    await user.click(within(dirty).getByRole("button", { name: "Stash and switch" }));
    await waitFor(() => {
      expect(calls("Switch").at(-1)).toEqual([ID, "feature/login", false, true]);
    });
  });

  it("searches the history and shows the files of a commit", async () => {
    const { user } = renderGit();
    await user.click(await screen.findByRole("tab", { name: "History" }));
    const list = await screen.findByRole("listbox", { name: "Commits" });
    expect(await within(list).findAllByRole("option")).toHaveLength(2);
    expect(await screen.findByRole("heading", { name: "Add the README" })).toBeInTheDocument();
    fireEvent.change(screen.getByRole("searchbox", { name: "Search messages, authors, hashes" }), {
      target: { value: "initial" },
    });
    await waitFor(() => {
      expect(
        within(screen.getByRole("listbox", { name: "Commits" })).getAllByRole("option"),
      ).toHaveLength(1);
    });
    expect(await screen.findByRole("table", { name: "Changes of main.go" })).toBeInTheDocument();
  });

  it("stashes, restores and drops after a confirmation", async () => {
    mockRepo.entries = [mockEntry("main.go")];
    const { user } = renderGit();
    await user.click(await screen.findByRole("tab", { name: "Stashes" }));
    await user.click(await screen.findByRole("button", { name: "Stash changes" }));
    const dialog = await screen.findByRole("dialog", { name: "Stash the changes" });
    fireEvent.change(within(dialog).getByRole("textbox", { name: "Message" }), {
      target: { value: "wip" },
    });
    await user.click(within(dialog).getByRole("button", { name: "Stash" }));
    await waitFor(() => {
      expect(calls("StashPush")).toEqual([
        [ID, { message: "wip", untracked: true, stagedOnly: false }],
      ]);
    });
    await user.click(await screen.findByRole("button", { name: "Drop" }));
    const drop = await screen.findByRole("alertdialog", { name: "Drop this stash?" });
    await user.click(within(drop).getByRole("button", { name: "Drop" }));
    await waitFor(() => {
      expect(calls("StashDrop")).toEqual([[ID, 0]]);
    });
  });

  it("warns about an operation in progress", async () => {
    mockRepo.operation = "merge";
    renderGit();
    expect(await screen.findByText(/A merge is in progress/)).toBeInTheDocument();
  });
});

describe("all repositories", () => {
  beforeAll(async () => {
    await initI18n("en");
  });

  it("filters the repositories", () => {
    const clean = mockProject({ id: "a", title: "clean" });
    const dirty = mockProject({ id: "b", title: "dirty" });
    const missing = mockProject({ id: "c", status: "missing" });
    if (dirty.git) dirty.git = { ...dirty.git, unstaged: 2, ahead: 1 };
    const rows = repositories([clean, dirty, missing]);
    expect(rows.map((p) => p.id)).toEqual(["a", "b"]);
    expect(filterRepositories(rows, ["modified"], "").map((p) => p.id)).toEqual(["b"]);
    expect(filterRepositories(rows, ["modified", "behind"], "")).toEqual([]);
    expect(filterRepositories(rows, [], "cle").map((p) => p.id)).toEqual(["a"]);
  });

  it("fetches the selected repositories and asks for the visible statuses", async () => {
    mockProjects.push(
      mockProject({ id: ID, title: "nexora" }),
      mockProject({ id: "other", title: "site" }),
    );
    const root = createRootRoute();
    const index = createRoute({
      getParentRoute: () => root,
      path: "/",
      component: AllRepositories,
    });
    const router = createRouter({
      routeTree: root.addChildren([index]),
      history: createMemoryHistory({ initialEntries: ["/"] }),
    });
    renderWithProviders(<RouterProvider router={router} />);
    const list = await screen.findByRole("grid", { name: "Repositories" });
    fireEvent.click(await within(list).findByText("nexora"));
    await waitFor(() => {
      expect(calls("RequestStatuses").length).toBeGreaterThan(0);
    });
    fireEvent.click(await screen.findByRole("button", { name: "Fetch 1 repositories" }));
    await waitFor(() => {
      expect(calls("FetchMany")).toEqual([[[ID]]]);
    });
  });
});
