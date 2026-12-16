// Single entry point to the Go backend. Features call `ipc`, never the
// generated bindings, so that errors are normalised and calls can be mocked.
import {
  type AppInfo,
  AppService,
  type BackupFile,
  BackupService,
  Browser,
  Clipboard,
  Dialogs,
  type DiscoveryProgress as RawDiscoveryProgress,
  type DiscoveryRoot,
  type DiscoveryRun,
  DiscoveryService,
  type DiscoveryStatus as RawDiscoveryStatus,
  type DiscoveryVolume,
  type Editor,
  type Exclusion as RawExclusion,
  type ExclusionRule as RawExclusionRule,
  type ExclusionTest as RawExclusionTest,
  type GitBranch,
  type GitBranchComparison,
  type GitCommit,
  type GitCommitDetail,
  type GitDetails,
  type GitDiff,
  type GitDiffLine,
  type GitDiffRequest,
  type GitEntry,
  type GitFileDiff,
  type GitHubAccount,
  type GitHubAttribution,
  type GitHubCollaborator,
  type GitHubCreateRequest,
  type GitHubDevice,
  type GitHubOrg,
  type GitHubPublishRequest,
  type GitHubRemoteRepo,
  type GitHubRepo,
  type GitHubRepositories,
  GitHubService,
  type GitHubStatus,
  type GitHunk,
  type GitImages,
  type GitInfo,
  type GitLogRequest,
  type GitPushRequest,
  GitService,
  type GitStash,
  type GitStashRequest,
  type GitStatus,
  type GitWarning,
  type IgnoredPath,
  type Job,
  JobsService,
  type Project,
  type ProjectActivity,
  type ProjectFilter,
  type ProjectMetadata,
  type ProjectPage as BoundProjectPage,
  ProjectsService,
  type ProjectSummary,
  SettingsService,
  Stream,
  type Tag,
  type TerminalActivity,
  type TerminalCommand,
  type TerminalHistoryEntry,
  type TerminalLayout,
  type TerminalOpenRequest,
  type TerminalProfile,
  type TerminalRunRequest,
  type TerminalSavedSession,
  TerminalService,
  type TerminalSession,
  type TerminalShell,
  type TerminalSuggestion,
} from "@/shared/lib/bindings";
import { toAppError } from "@/shared/lib/errors";

/**
 * Generated types use TypeScript enums for Go string constants; the
 * interface compares them with plain strings.
 */
type Plain<T> = T extends string
  ? string
  : T extends readonly (infer U)[]
    ? Plain<U>[]
    : T extends object
      ? { [K in keyof T]: Plain<T[K]> }
      : T;

export type DiscoveryProgress = Plain<RawDiscoveryProgress>;
export type DiscoveryStatus = Plain<RawDiscoveryStatus>;
export type ExclusionRule = Plain<RawExclusionRule>;
export type ExclusionTest = Plain<RawExclusionTest>;
export type Exclusion = Plain<RawExclusion>;
export type { BackupFile, Editor, IgnoredPath, ProjectActivity, ProjectMetadata, Tag };
/** Kinds of the exclusions the user can add. */
export type UserRuleKind = "path" | "name" | "glob";
export type {
  AppInfo,
  DiscoveryRoot,
  DiscoveryRun,
  DiscoveryVolume,
  GitBranch,
  GitBranchComparison,
  GitCommit,
  GitCommitDetail,
  GitDetails,
  GitDiff,
  GitDiffLine,
  GitDiffRequest,
  GitEntry,
  GitFileDiff,
  GitHubAccount,
  GitHubAttribution,
  GitHubCollaborator,
  GitHubCreateRequest,
  GitHubDevice,
  GitHubOrg,
  GitHubPublishRequest,
  GitHubRemoteRepo,
  GitHubRepo,
  GitHubRepositories,
  GitHubStatus,
  GitHunk,
  GitImages,
  GitInfo,
  GitLogRequest,
  GitPushRequest,
  GitStash,
  GitStashRequest,
  GitStatus,
  GitWarning,
  Job,
  Project,
  ProjectSummary,
  TerminalActivity,
  TerminalCommand,
  TerminalHistoryEntry,
  TerminalLayout,
  TerminalOpenRequest,
  TerminalProfile,
  TerminalRunRequest,
  TerminalSavedSession,
  TerminalSession,
  TerminalShell,
  TerminalSuggestion,
};

/** A connection to a Go stream (the subset of WebSocket used here). */
export interface StreamSocket {
  binaryType: "arraybuffer" | "blob";
  readonly readyState: number;
  onopen: ((event: Event) => void) | null;
  onmessage: ((event: MessageEvent) => void) | null;
  onclose: ((event: CloseEvent) => void) | null;
  send(data: Uint8Array): void;
  close(): void;
}

/** Link schemes that may be opened in the browser. */
const OPENABLE_SCHEMES = new Set(["http:", "https:"]);

/** Filter of ProjectsService.List: every field is optional. */
export type ProjectQuery = Partial<ProjectFilter>;

/** A page of projects whose item list is never null. */
export type ProjectPage = Omit<BoundProjectPage, "items"> & { items: ProjectSummary[] };

const EMPTY_FILTER: ProjectFilter = {
  text: "",
  statuses: [],
  allStatuses: false,
  tags: [],
  languages: [],
  technologies: [],
  favoritesOnly: false,
  volumeId: "",
  github: null,
  gitStates: [],
  limit: 0,
  offset: 0,
};

/** Values of the settings, keyed by setting key ("appearance.theme"). */
export type SettingValues = Record<string, unknown>;

async function call<T>(name: string, fn: () => Promise<T>): Promise<T> {
  const start = performance.now();
  try {
    return await fn();
  } catch (error) {
    throw toAppError(error);
  } finally {
    if (import.meta.env.DEV) {
      console.debug(`[ipc] ${name} ${(performance.now() - start).toFixed(1)} ms`);
    }
  }
}

export type LogLevel = "error" | "warn" | "info";

export const ipc = {
  app: {
    info: (): Promise<AppInfo> => call("AppService.Info", () => AppService.Info()),
    /** Writes a frontend error to the application log. Never throws. */
    log: (level: LogLevel, message: string): Promise<void> =>
      call("AppService.LogFrontend", () => AppService.LogFrontend(level, message)).catch(
        () => undefined,
      ),
  },
  settings: {
    getAll: async (): Promise<SettingValues> =>
      (await call("SettingsService.GetAll", () => SettingsService.GetAll())) ?? {},
    set: (values: SettingValues): Promise<void> =>
      call("SettingsService.Set", () => SettingsService.Set(values)),
    reset: (keys: string[] = []): Promise<void> =>
      call("SettingsService.Reset", () => SettingsService.Reset(keys)),
  },
  discovery: {
    volumes: async (): Promise<DiscoveryVolume[]> =>
      (await call("DiscoveryService.Volumes", () => DiscoveryService.Volumes())) ?? [],
    setVolumeIncluded: (id: string, included: boolean): Promise<void> =>
      call("DiscoveryService.SetVolumeIncluded", () =>
        DiscoveryService.SetVolumeIncluded(id, included),
      ),
    roots: async (): Promise<DiscoveryRoot[]> =>
      (await call("DiscoveryService.Roots", () => DiscoveryService.Roots())) ?? [],
    addRoot: (path: string): Promise<void> =>
      call("DiscoveryService.AddRoot", () => DiscoveryService.AddRoot(path)),
    removeRoot: (id: string): Promise<void> =>
      call("DiscoveryService.RemoveRoot", () => DiscoveryService.RemoveRoot(id)),
    status: (): Promise<DiscoveryStatus> =>
      call("DiscoveryService.Status", () => DiscoveryService.Status()),
    start: (): Promise<string> => call("DiscoveryService.Start", () => DiscoveryService.Start()),
    /** Searches one drive or folder now; returns the job ID. */
    scanFolder: (path: string): Promise<string> =>
      call("DiscoveryService.ScanFolder", () => DiscoveryService.ScanFolder(path)),
    pause: (): Promise<void> => call("DiscoveryService.Pause", () => DiscoveryService.Pause()),
    resume: (): Promise<void> => call("DiscoveryService.Resume", () => DiscoveryService.Resume()),
    cancel: (): Promise<void> => call("DiscoveryService.Cancel", () => DiscoveryService.Cancel()),
    runs: async (): Promise<DiscoveryRun[]> =>
      (await call("DiscoveryService.Runs", () => DiscoveryService.Runs())) ?? [],
    /** Adds any folder as a project; returns its ID. */
    addProject: (path: string): Promise<string> =>
      call("DiscoveryService.AddProject", () => DiscoveryService.AddProject(path)),
    /** Moves the project folder to the recycle bin (confirmed by the user first). */
    deleteFromDisk: (id: string): Promise<void> =>
      call("DiscoveryService.DeleteFromDisk", () => DiscoveryService.DeleteFromDisk(id)),
    ignoreProject: (id: string): Promise<void> =>
      call("DiscoveryService.IgnoreProject", () => DiscoveryService.IgnoreProject(id)),
    excludePath: (path: string): Promise<void> =>
      call("DiscoveryService.ExcludePath", () => DiscoveryService.ExcludePath(path)),
    testExclusion: (path: string): Promise<ExclusionTest> =>
      call("DiscoveryService.TestExclusion", () => DiscoveryService.TestExclusion(path)),
    /** Built-in exclusions (with their state), then the user's. */
    exclusions: async (): Promise<Exclusion[]> =>
      (await call("DiscoveryService.Exclusions", () => DiscoveryService.Exclusions())) ?? [],
    /** Adds an exclusion: "path", "name" or "glob", limited to scope when not empty. */
    addExclusion: (kind: UserRuleKind, pattern: string, scope = ""): Promise<string> =>
      call("DiscoveryService.AddExclusion", () =>
        DiscoveryService.AddExclusion(kind, pattern, scope),
      ),
    removeExclusion: (id: string): Promise<void> =>
      call("DiscoveryService.RemoveExclusion", () => DiscoveryService.RemoveExclusion(id)),
    /** Switches a built-in exclusion on or off. */
    setDefaultExclusion: (kind: string, pattern: string, enabled: boolean): Promise<void> =>
      call("DiscoveryService.SetDefaultExclusion", () =>
        DiscoveryService.SetDefaultExclusion(kind, pattern, enabled),
      ),
    /** Folders hidden with "Hide in NEXORA". */
    ignoredPaths: async (): Promise<IgnoredPath[]> =>
      (await call("DiscoveryService.IgnoredPaths", () => DiscoveryService.IgnoredPaths())) ?? [],
    /** Shows a hidden folder again; returns its project ID ("" when the folder is gone). */
    restoreIgnored: (key: string): Promise<string> =>
      call("DiscoveryService.RestoreIgnored", () => DiscoveryService.RestoreIgnored(key)),
  },
  projects: {
    /** One page of projects (1,000 at most), favorites first, then by name. */
    list: async (query: ProjectQuery = {}): Promise<ProjectPage> => {
      const page = await call("ProjectsService.List", () =>
        ProjectsService.List({ ...EMPTY_FILTER, ...query }),
      );
      return { ...page, items: page.items ?? [] };
    },
    get: (id: string): Promise<Project> =>
      call("ProjectsService.Get", () => ProjectsService.Get(id)),
    setFavorite: (id: string, favorite: boolean): Promise<void> =>
      call("ProjectsService.SetFavorite", () => ProjectsService.SetFavorite(id, favorite)),
    setFavorites: (ids: string[], favorite: boolean): Promise<void> =>
      call("ProjectsService.SetFavorites", () => ProjectsService.SetFavorites(ids, favorite)),
    update: (id: string, metadata: ProjectMetadata): Promise<void> =>
      call("ProjectsService.Update", () => ProjectsService.Update(id, metadata)),
    /** Archives, hides or restores ("active") projects. */
    setStatus: (ids: string[], status: "active" | "archived" | "hidden"): Promise<void> =>
      call("ProjectsService.SetStatus", () => ProjectsService.SetStatus(ids, status)),
    /** Takes projects out of NEXORA; the folders are never touched. */
    remove: (ids: string[], forget: boolean): Promise<void> =>
      call("ProjectsService.Remove", () => ProjectsService.Remove(ids, forget)),
    /** Points a missing project to the folder it moved to. */
    relocate: (id: string, path: string): Promise<void> =>
      call("ProjectsService.Relocate", () => ProjectsService.Relocate(id, path)),
    open: (id: string, target: "editor" | "explorer"): Promise<void> =>
      call("ProjectsService.Open", () => ProjectsService.Open(id, target)),
    activity: async (id: string): Promise<ProjectActivity[]> =>
      (await call("ProjectsService.Activity", () => ProjectsService.Activity(id))) ?? [],
    editors: async (): Promise<Editor[]> =>
      (await call("ProjectsService.Editors", () => ProjectsService.Editors())) ?? [],
    tags: async (): Promise<Tag[]> =>
      (await call("ProjectsService.Tags", () => ProjectsService.Tags())) ?? [],
    /** Creates a tag (or finds it by name) and gives it to ids. */
    createTag: (name: string, color: string, ids: string[] = []): Promise<Tag> =>
      call("ProjectsService.CreateTag", () => ProjectsService.CreateTag(name, color, ids)),
    updateTag: (id: string, name: string, color: string): Promise<void> =>
      call("ProjectsService.UpdateTag", () => ProjectsService.UpdateTag(id, name, color)),
    deleteTag: (id: string): Promise<void> =>
      call("ProjectsService.DeleteTag", () => ProjectsService.DeleteTag(id)),
    mergeTags: (source: string, target: string): Promise<void> =>
      call("ProjectsService.MergeTags", () => ProjectsService.MergeTags(source, target)),
    setTag: (ids: string[], tagId: string, add: boolean): Promise<void> =>
      call("ProjectsService.SetTag", () => ProjectsService.SetTag(ids, tagId, add)),
    /** Opens a file of a project in its editor. */
    openFile: (id: string, path: string): Promise<void> =>
      call("ProjectsService.OpenFile", () => ProjectsService.OpenFile(id, path)),
  },
  git: {
    info: (): Promise<GitInfo> => call("GitService.Info", () => GitService.Info()),
    /** Reads the status of a project's repository now. */
    status: (projectId: string): Promise<GitStatus> =>
      call("GitService.Status", () => GitService.Status(projectId)),
    /** Reads the status of every repository in the background; returns the job ID. */
    refresh: (): Promise<string> => call("GitService.Refresh", () => GitService.Refresh()),
    /** Reads the status of the projects shown on the screen first. */
    requestStatuses: (ids: string[]): Promise<void> =>
      call("GitService.RequestStatuses", () => GitService.RequestStatuses(ids)),
    details: (projectId: string): Promise<GitDetails> =>
      call("GitService.Details", () => GitService.Details(projectId)),
    diff: (projectId: string, req: GitDiffRequest): Promise<GitDiff> =>
      call("GitService.Diff", () => GitService.Diff(projectId, req)),
    images: (projectId: string, path: string, staged: boolean): Promise<GitImages> =>
      call("GitService.Images", () => GitService.Images(projectId, path, staged)),
    stage: (projectId: string, paths: string[]): Promise<void> =>
      call("GitService.Stage", () => GitService.Stage(projectId, paths)),
    stageAll: (projectId: string): Promise<void> =>
      call("GitService.StageAll", () => GitService.StageAll(projectId)),
    unstage: (projectId: string, paths: string[]): Promise<void> =>
      call("GitService.Unstage", () => GitService.Unstage(projectId, paths)),
    /** Throws away changes; untracked files go to the recycle bin. */
    discard: (
      projectId: string,
      tracked: string[],
      untracked: string[],
      permanent: boolean,
    ): Promise<void> =>
      call("GitService.Discard", () =>
        GitService.Discard(projectId, tracked, untracked, permanent),
      ),
    commit: (projectId: string, message: string, amend: boolean): Promise<string> =>
      call("GitService.Commit", () => GitService.Commit(projectId, message, amend)),
    commitWarnings: async (projectId: string): Promise<GitWarning[]> =>
      (await call("GitService.CommitWarnings", () => GitService.CommitWarnings(projectId))) ?? [],
    setIdentity: (projectId: string, name: string, email: string, global: boolean): Promise<void> =>
      call("GitService.SetIdentity", () => GitService.SetIdentity(projectId, name, email, global)),
    fetch: (projectId: string, remote = ""): Promise<void> =>
      call("GitService.Fetch", () => GitService.Fetch(projectId, remote)),
    /** Fetches several repositories in a background job; returns its ID. */
    fetchMany: (ids: string[]): Promise<string> =>
      call("GitService.FetchMany", () => GitService.FetchMany(ids)),
    pull: (projectId: string, autostash: boolean): Promise<void> =>
      call("GitService.Pull", () => GitService.Pull(projectId, autostash)),
    push: (projectId: string, req: GitPushRequest): Promise<void> =>
      call("GitService.Push", () => GitService.Push(projectId, req)),
    branches: async (projectId: string): Promise<GitBranch[]> =>
      (await call("GitService.Branches", () => GitService.Branches(projectId))) ?? [],
    /** Checks a branch out; a remote branch gets a local tracking branch. */
    switchBranch: (
      projectId: string,
      branch: string,
      remote: boolean,
      stash: boolean,
    ): Promise<void> =>
      call("GitService.Switch", () => GitService.Switch(projectId, branch, remote, stash)),
    createBranch: (
      projectId: string,
      name: string,
      start: string,
      checkout: boolean,
    ): Promise<void> =>
      call("GitService.CreateBranch", () =>
        GitService.CreateBranch(projectId, name, start, checkout),
      ),
    deleteBranch: (projectId: string, name: string, force: boolean): Promise<void> =>
      call("GitService.DeleteBranch", () => GitService.DeleteBranch(projectId, name, force)),
    deleteRemoteBranch: (projectId: string, remoteBranch: string): Promise<void> =>
      call("GitService.DeleteRemoteBranch", () =>
        GitService.DeleteRemoteBranch(projectId, remoteBranch),
      ),
    renameBranch: (projectId: string, from: string, to: string): Promise<void> =>
      call("GitService.RenameBranch", () => GitService.RenameBranch(projectId, from, to)),
    log: async (projectId: string, req: GitLogRequest): Promise<GitCommit[]> =>
      (await call("GitService.Log", () => GitService.Log(projectId, req))) ?? [],
    commitDetail: (projectId: string, hash: string): Promise<GitCommitDetail> =>
      call("GitService.CommitDetail", () => GitService.CommitDetail(projectId, hash)),
    stashes: async (projectId: string): Promise<GitStash[]> =>
      (await call("GitService.Stashes", () => GitService.Stashes(projectId))) ?? [],
    stashPush: (projectId: string, req: GitStashRequest): Promise<void> =>
      call("GitService.StashPush", () => GitService.StashPush(projectId, req)),
    stashDiff: async (projectId: string, index: number): Promise<GitFileDiff[]> =>
      (await call("GitService.StashDiff", () => GitService.StashDiff(projectId, index))) ?? [],
    stashApply: (projectId: string, index: number, pop: boolean): Promise<void> =>
      call("GitService.StashApply", () => GitService.StashApply(projectId, index, pop)),
    stashDrop: (projectId: string, index: number): Promise<void> =>
      call("GitService.StashDrop", () => GitService.StashDrop(projectId, index)),
    /** Removes the last commit (its changes staged again); refused once pushed. */
    undoCommit: (projectId: string): Promise<void> =>
      call("GitService.UndoCommit", () => GitService.UndoCommit(projectId)),
    cherryPick: (projectId: string, hash: string): Promise<void> =>
      call("GitService.CherryPick", () => GitService.CherryPick(projectId, hash)),
    revert: (projectId: string, hash: string): Promise<void> =>
      call("GitService.Revert", () => GitService.Revert(projectId, hash)),
    createTag: (projectId: string, name: string, hash: string, message: string): Promise<void> =>
      call("GitService.CreateTag", () => GitService.CreateTag(projectId, name, hash, message)),
    merge: (projectId: string, branch: string, squash: boolean): Promise<void> =>
      call("GitService.Merge", () => GitService.Merge(projectId, branch, squash)),
    rebase: (projectId: string, onto: string): Promise<void> =>
      call("GitService.Rebase", () => GitService.Rebase(projectId, onto)),
    /** Continues, or with abort abandons, the operation in progress. */
    continueOperation: (projectId: string, abort: boolean): Promise<void> =>
      call("GitService.ContinueOperation", () => GitService.ContinueOperation(projectId, abort)),
    resolveConflict: (projectId: string, path: string, side: "ours" | "theirs"): Promise<void> =>
      call("GitService.ResolveConflict", () => GitService.ResolveConflict(projectId, path, side)),
    ignore: (projectId: string, pattern: string): Promise<void> =>
      call("GitService.Ignore", () => GitService.Ignore(projectId, pattern)),
    compareBranches: (
      projectId: string,
      base: string,
      head: string,
    ): Promise<GitBranchComparison> =>
      call("GitService.CompareBranches", () => GitService.CompareBranches(projectId, base, head)),
    /** The stash left on the current branch ("Leave my changes"), or -1. */
    leftChanges: (projectId: string): Promise<number> =>
      call("GitService.LeftChanges", () => GitService.LeftChanges(projectId)),
  },
  github: {
    status: (): Promise<GitHubStatus> => call("GitHubService.Status", () => GitHubService.Status()),
    /** Connects with a personal access token, kept in the system vault. */
    loginWithToken: (token: string): Promise<GitHubAccount> =>
      call("GitHubService.LoginWithToken", () => GitHubService.LoginWithToken(token)),
    deviceStart: (extraScopes: string[]): Promise<GitHubDevice> =>
      call("GitHubService.DeviceStart", () => GitHubService.DeviceStart(extraScopes)),
    deviceWait: (id: string): Promise<GitHubAccount> =>
      call("GitHubService.DeviceWait", () => GitHubService.DeviceWait(id)),
    deviceCancel: (id: string): Promise<void> =>
      call("GitHubService.DeviceCancel", () => GitHubService.DeviceCancel(id)),
    logout: (): Promise<void> => call("GitHubService.Logout", () => GitHubService.Logout()),
    repositories: (): Promise<GitHubRepositories> =>
      call("GitHubService.Repositories", () => GitHubService.Repositories()),
    project: (projectId: string): Promise<GitHubRepo> =>
      call("GitHubService.Project", () => GitHubService.Project(projectId)),
    refresh: (projectId: string): Promise<GitHubRepo> =>
      call("GitHubService.Refresh", () => GitHubService.Refresh(projectId)),
    /** Refreshes every repository in the background; returns the job ID. */
    refreshAll: (): Promise<string> =>
      call("GitHubService.RefreshAll", () => GitHubService.RefreshAll()),
    userRepositories: async (force: boolean): Promise<GitHubRemoteRepo[]> =>
      (await call("GitHubService.UserRepositories", () => GitHubService.UserRepositories(force))) ??
      [],
    organizations: async (): Promise<GitHubOrg[]> =>
      (await call("GitHubService.Organizations", () => GitHubService.Organizations())) ?? [],
    clone: (url: string, parent: string, name: string): Promise<string> =>
      call("GitHubService.Clone", () => GitHubService.Clone(url, parent, name)),
    createRepository: (req: GitHubCreateRequest): Promise<string> =>
      call("GitHubService.CreateRepository", () => GitHubService.CreateRepository(req)),
    publish: (projectId: string, req: GitHubPublishRequest): Promise<void> =>
      call("GitHubService.Publish", () => GitHubService.Publish(projectId, req)),
    fork: (projectId: string, org: string): Promise<void> =>
      call("GitHubService.Fork", () => GitHubService.Fork(projectId, org)),
    syncFork: (projectId: string): Promise<void> =>
      call("GitHubService.SyncFork", () => GitHubService.SyncFork(projectId)),
    updateRemoteURL: (projectId: string): Promise<void> =>
      call("GitHubService.UpdateRemoteURL", () => GitHubService.UpdateRemoteURL(projectId)),
    collaborators: async (projectId: string): Promise<GitHubCollaborator[]> =>
      (await call("GitHubService.Collaborators", () => GitHubService.Collaborators(projectId))) ??
      [],
    attribution: (projectId: string): Promise<GitHubAttribution> =>
      call("GitHubService.Attribution", () => GitHubService.Attribution(projectId)),
  },
  terminal: {
    shells: async (): Promise<TerminalShell[]> =>
      (await call("TerminalService.Shells", () => TerminalService.Shells())) ?? [],
    /** Opens a terminal in the folder of projectId ("" : the home folder). */
    start: (
      shellId: string,
      projectId: string,
      cols: number,
      rows: number,
    ): Promise<TerminalSession> =>
      call("TerminalService.Start", () => TerminalService.Start(shellId, projectId, cols, rows)),
    /** Opens a path printed in a terminal in the editor, or shows it in the explorer. */
    openPath: (id: string, path: string, line: number, column: number): Promise<void> =>
      call("TerminalService.OpenPath", () => TerminalService.OpenPath(id, path, line, column)),
    sessions: async (): Promise<TerminalSession[]> =>
      (await call("TerminalService.Sessions", () => TerminalService.Sessions())) ?? [],
    resize: (id: string, cols: number, rows: number): Promise<void> =>
      call("TerminalService.Resize", () => TerminalService.Resize(id, cols, rows)),
    close: (id: string): Promise<void> =>
      call("TerminalService.Close", () => TerminalService.Close(id)),
    /** Opens a terminal with a profile, or a shell, in a project or the home folder. */
    open: (req: TerminalOpenRequest): Promise<TerminalSession> =>
      call("TerminalService.Open", () => TerminalService.Open(req)),
    rename: (id: string, title: string): Promise<void> =>
      call("TerminalService.Rename", () => TerminalService.Rename(id, title)),
    /** Whether a program runs in each terminal. */
    activity: async (): Promise<TerminalActivity[]> =>
      (await call("TerminalService.Activity", () => TerminalService.Activity())) ?? [],
    /** Closes the application although programs run in terminals. */
    confirmClose: (): Promise<void> =>
      call("TerminalService.ConfirmClose", () => TerminalService.ConfirmClose()),
    profiles: async (projectId: string): Promise<TerminalProfile[]> =>
      (await call("TerminalService.Profiles", () => TerminalService.Profiles(projectId))) ?? [],
    saveProfile: (p: TerminalProfile): Promise<TerminalProfile> =>
      call("TerminalService.SaveProfile", () => TerminalService.SaveProfile(p)),
    duplicateProfile: (id: string, name: string): Promise<TerminalProfile> =>
      call("TerminalService.DuplicateProfile", () => TerminalService.DuplicateProfile(id, name)),
    deleteProfile: (id: string): Promise<void> =>
      call("TerminalService.DeleteProfile", () => TerminalService.DeleteProfile(id)),
    reorderProfiles: (ids: string[]): Promise<void> =>
      call("TerminalService.ReorderProfiles", () => TerminalService.ReorderProfiles(ids)),
    approveStartup: (id: string): Promise<void> =>
      call("TerminalService.ApproveStartup", () => TerminalService.ApproveStartup(id)),
    suggestedProfiles: async (projectId: string): Promise<TerminalProfile[]> =>
      (await call("TerminalService.SuggestedProfiles", () =>
        TerminalService.SuggestedProfiles(projectId),
      )) ?? [],
    commands: async (projectId: string): Promise<TerminalCommand[]> =>
      (await call("TerminalService.Commands", () => TerminalService.Commands(projectId))) ?? [],
    saveCommand: (c: TerminalCommand): Promise<TerminalCommand> =>
      call("TerminalService.SaveCommand", () => TerminalService.SaveCommand(c)),
    deleteCommand: (id: string): Promise<void> =>
      call("TerminalService.DeleteCommand", () => TerminalService.DeleteCommand(id)),
    suggestedCommands: async (projectId: string): Promise<TerminalSuggestion[]> =>
      (await call("TerminalService.SuggestedCommands", () =>
        TerminalService.SuggestedCommands(projectId),
      )) ?? [],
    /** Runs a saved command or a suggestion, approved by the user. */
    runCommand: (req: TerminalRunRequest): Promise<TerminalSession> =>
      call("TerminalService.RunCommand", () => TerminalService.RunCommand(req)),
    history: async (projectId: string, limit: number): Promise<TerminalHistoryEntry[]> =>
      (await call("TerminalService.History", () => TerminalService.History(projectId, limit))) ??
      [],
    saveLayout: (layout: string, sessions: TerminalSavedSession[]): Promise<void> =>
      call("TerminalService.SaveLayout", () => TerminalService.SaveLayout(layout, sessions)),
    layout: (): Promise<TerminalLayout> =>
      call("TerminalService.Layout", () => TerminalService.Layout()),
    restore: (saved: TerminalSavedSession, cols: number, rows: number): Promise<TerminalSession> =>
      call("TerminalService.Restore", () => TerminalService.Restore(saved, cols, rows)),
    /** Opens the binary stream that carries terminal input and output. */
    connect: (): StreamSocket => Stream("terminal") as StreamSocket,
  },
  backup: {
    /** Backups of the database, newest first. */
    list: async (): Promise<BackupFile[]> =>
      (await call("BackupService.List", () => BackupService.List())) ?? [],
    create: (): Promise<BackupFile> => call("BackupService.Create", () => BackupService.Create()),
    /** Restarts the application on the backup (the current database is kept). */
    restore: (name: string): Promise<void> =>
      call("BackupService.Restore", () => BackupService.Restore(name)),
    /** Shows the backups folder in the file explorer. */
    reveal: (): Promise<void> => call("BackupService.Reveal", () => BackupService.Reveal()),
  },
  clipboard: {
    readText: (): Promise<string> => call("Clipboard.Text", () => Clipboard.Text()),
    writeText: (text: string): Promise<void> =>
      call("Clipboard.SetText", () => Clipboard.SetText(text)),
  },
  browser: {
    /** Opens a web link in the default browser; other schemes are refused. */
    openURL: async (url: string): Promise<boolean> => {
      let parsed: URL;
      try {
        parsed = new URL(url);
      } catch {
        return false;
      }
      if (!OPENABLE_SCHEMES.has(parsed.protocol)) return false;
      await call("Browser.OpenURL", () => Browser.OpenURL(parsed.href));
      return true;
    },
  },
  dialogs: {
    /** Native folder picker. Returns null when the user cancels. */
    chooseFolder: async (title: string): Promise<string | null> => {
      const path = await call("Dialogs.OpenFile", () =>
        Dialogs.OpenFile({
          Title: title,
          CanChooseDirectories: true,
          CanChooseFiles: false,
          CanCreateDirectories: false,
          AllowsMultipleSelection: false,
        }),
      );
      return path === "" ? null : path;
    },
  },
  jobs: {
    list: async (): Promise<Job[]> =>
      (await call("JobsService.List", () => JobsService.List())) ?? [],
    cancel: (id: string): Promise<void> => call("JobsService.Cancel", () => JobsService.Cancel(id)),
    pause: (id: string): Promise<void> => call("JobsService.Pause", () => JobsService.Pause(id)),
    resume: (id: string): Promise<void> => call("JobsService.Resume", () => JobsService.Resume(id)),
  },
};
