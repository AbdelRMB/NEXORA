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
  type GitInfo,
  GitService,
  type GitStatus,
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
  TerminalService,
  type TerminalSession,
  type TerminalShell,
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
  GitInfo,
  GitStatus,
  Job,
  Project,
  ProjectSummary,
  TerminalSession,
  TerminalShell,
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
  },
  git: {
    info: (): Promise<GitInfo> => call("GitService.Info", () => GitService.Info()),
    /** Reads the status of a project's repository now. */
    status: (projectId: string): Promise<GitStatus> =>
      call("GitService.Status", () => GitService.Status(projectId)),
    /** Reads the status of every repository in the background; returns the job ID. */
    refresh: (): Promise<string> => call("GitService.Refresh", () => GitService.Refresh()),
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
