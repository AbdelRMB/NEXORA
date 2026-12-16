// Stand-in for src/shared/lib/bindings.ts, used by tests and by the
// browser-only development mode (pnpm dev:web), where no Go backend runs.
import type {
  Activity as ProjectActivity,
  AppInfo,
  DiscoveryRoot,
  DiscoveryRun,
  DiscoveryStatus,
  DiscoveryVolume,
  Editor,
  ExclusionTest,
  GitBranch,
  GitBranchComparison,
  GitCommit,
  GitCommitDetail,
  GitDetails,
  GitDiff,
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
  ProjectFilter,
  ProjectMetadata,
  ProjectPage,
  ProjectSummary,
  Tag,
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
} from "@/bindings/github.com/AbdelRMB/NEXORA/internal/app/dto";
import { type BackupFile, BackupKind } from "@/bindings/github.com/AbdelRMB/NEXORA/internal/db";
import {
  type Exclusion,
  type IgnoredPath,
  RuleKind,
  RuleSource,
} from "@/bindings/github.com/AbdelRMB/NEXORA/internal/discovery";

export type {
  DatabaseDamaged,
  GitCommitCreated,
  GitHubRepositoriesChanged,
  GitOperationCompleted,
  ProjectOpened,
  TerminalCloseRequested,
} from "@/bindings/github.com/AbdelRMB/NEXORA/internal/app";
export type {
  AppInfo,
  AppPaths,
  DiscoveryRoot,
  DiscoveryRun,
  DiscoveryStatus,
  DiscoveryVolume,
  Editor,
  ExclusionTest,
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
  Activity as ProjectActivity,
  ProjectFilter,
  ProjectMetadata,
  ProjectPage,
  ProjectSummary,
  SettingDefinition,
  Tag,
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
} from "@/bindings/github.com/AbdelRMB/NEXORA/internal/app/dto";
export type {
  JobFinished,
  JobProgress,
  SettingsChanged,
} from "@/bindings/github.com/AbdelRMB/NEXORA/internal/core";
export type {
  Completed as DiscoveryCompleted,
  Failed as DiscoveryFailed,
  Progress as DiscoveryProgress,
  Started as DiscoveryStarted,
  Exclusion,
  Rule as ExclusionRule,
  RemotesChanged as GitRemotesChanged,
  IgnoredPath,
  LanguagesDetected,
  ProjectsDiscovered,
  ProjectsMissing,
  Verified as ProjectsVerified,
  RootCompleted,
} from "@/bindings/github.com/AbdelRMB/NEXORA/internal/discovery";
export type { StatusChanged as GitStatusChanged } from "@/bindings/github.com/AbdelRMB/NEXORA/internal/git";
export type {
  AccountChanged as GitHubAccountChanged,
  ConnectionChanged as GitHubConnectionChanged,
  RateLimit as GitHubRateLimit,
} from "@/bindings/github.com/AbdelRMB/NEXORA/internal/github";
export type { BackupFile };
export { BackupKind };

export const mockAppInfo: AppInfo = {
  version: "0.0.0-web",
  commit: "mock",
  os: "web",
  arch: "mock",
  goVersion: "none",
  paths: { data: "/mock/data", logs: "/mock/logs", cache: "/mock/cache" },
};

const resolveVoid = (): Promise<void> => Promise.resolve();

export const AppService: {
  Info: () => Promise<AppInfo>;
  LogFrontend: (level: string, message: string) => Promise<void>;
} = {
  Info: () => Promise.resolve(mockAppInfo),
  LogFrontend: resolveVoid,
};

type Listener = (event: { name: string; data: unknown }) => void;
const listeners = new Map<string, Set<Listener>>();

/** Simulates the Wails event runtime. Tests emit with mockEmit. */
export const Events = {
  On(name: string, callback: Listener): () => void {
    const set = listeners.get(name) ?? new Set<Listener>();
    set.add(callback);
    listeners.set(name, set);
    return () => set.delete(callback);
  },
};

export function mockEmit(name: string, data: unknown): void {
  for (const callback of listeners.get(name) ?? []) {
    callback({ name, data });
  }
}

const DEFAULT_SETTINGS: Record<string, unknown> = {
  "general.language": "system",
  "appearance.theme": "system",
  "appearance.accent": "#5b5bd6",
  "appearance.reduceMotion": false,
  "advanced.logLevel": "info",
  "discovery.mode": "full_computer",
  "discovery.nestedRepositories": false,
  "discovery.followSymlinks": false,
  "discovery.includeBare": false,
  "discovery.concurrency": 0,
  "discovery.maxDepth": 64,
  "discovery.verifyInterval": 15,
  "discovery.watchLimit": 100,
  "discovery.rescanInterval": 24,
  "discovery.rescanWhenIdle": true,
  "discovery.rescanOnPower": true,
  "discovery.pauseOnBattery": true,
  "discovery.throttleWhenBusy": true,
  "discovery.submodulesAsProjects": false,
  "git.path": "",
  "backup.daily": true,
  "editor.default": "",
  "editor.customCommand": "",
  "backup.keep": 7,
  "terminal.customShellPath": "",
  "terminal.customShellArgs": "",
  "terminal.fontFamily": "",
  "terminal.fontSize": 13,
  "terminal.lineHeight": 120,
  "terminal.cursorStyle": "block",
  "terminal.cursorBlink": true,
  "terminal.copyOnSelect": false,
  "terminal.rightClick": "copyPaste",
  "terminal.warnMultilinePaste": true,
  "terminal.defaultShell": "",
  "terminal.maxSessions": 50,
  "terminal.scrollbackMB": 2,
  "terminal.restore": true,
  "terminal.restoreContent": true,
  "terminal.runStartupOnRestore": false,
  // The first-run assistant is shown only by the tests that ask for it.
};

/** Settings kept in memory; reset between tests by resetMocks. */
export const mockSettings: Record<string, unknown> = { ...DEFAULT_SETTINGS };

// Browser-only mode: "?lang=en-XA" opens the interface in that language
// (pseudo-localisation screenshots, scripts/pseudo-screenshots.js).
if (typeof location !== "undefined") {
  const lang = new URLSearchParams(location.search).get("lang");
  if (lang) mockSettings["general.language"] = lang;
}

export const SettingsService = {
  GetAll: (): Promise<Record<string, unknown>> => Promise.resolve({ ...mockSettings }),
  Set: (values: Record<string, unknown>): Promise<void> => {
    Object.assign(mockSettings, values);
    mockEmit("settings.changed", { keys: Object.keys(values).sort() });
    return Promise.resolve();
  },
  Reset: (keys: string[] | null): Promise<void> => {
    for (const key of keys?.length ? keys : Object.keys(DEFAULT_SETTINGS)) {
      mockSettings[key] = DEFAULT_SETTINGS[key];
    }
    return Promise.resolve();
  },
  Schema: () => Promise.resolve([]),
};

/** Background jobs returned by JobsService.List. */
export const mockJobs: Job[] = [];

type JobControl = (id: string) => Promise<void>;

export const JobsService: {
  List: () => Promise<Job[]>;
  Cancel: JobControl;
  Pause: JobControl;
  Resume: JobControl;
} = {
  List: () => Promise.resolve([...mockJobs]),
  Cancel: resolveVoid,
  Pause: resolveVoid,
  Resume: resolveVoid,
};

/** State of the simulated discovery backend; reset between tests. */
export const mockDiscovery: {
  volumes: DiscoveryVolume[];
  roots: DiscoveryRoot[];
  runs: DiscoveryRun[];
  status: DiscoveryStatus;
  exclusions: Exclusion[];
  ignored: IgnoredPath[];
  /** Folders passed to ScanFolder. */
  scanned: string[];
  /** Folder returned by the folder picker; empty when cancelled. */
  pickedFolder: string;
} = emptyDiscovery();

function emptyDiscovery(): typeof mockDiscovery {
  return {
    volumes: [
      {
        id: "vol-c",
        root: "C:\\",
        label: "System",
        kind: "fixed",
        fileSystem: "NTFS",
        ssd: true,
        total: 512_000_000_000,
        free: 128_000_000_000,
        included: true,
        present: true,
        lastScannedAt: 0,
      },
    ],
    roots: [],
    runs: [],
    status: { running: false, jobId: "", jobState: "", progress: null },
    exclusions: [
      {
        kind: RuleKind.RulePath,
        pattern: "C:\\Windows",
        source: RuleSource.SourceSystem,
        enabled: true,
      },
      {
        kind: RuleKind.RuleName,
        pattern: "node_modules",
        source: RuleSource.SourceDefault,
        enabled: true,
      },
      {
        kind: RuleKind.RuleSuffix,
        pattern: "AppData/Local/Temp",
        source: RuleSource.SourceDefault,
        enabled: true,
      },
    ],
    ignored: [],
    scanned: [],
    pickedFolder: "",
  };
}

const removeById = (list: { id: string }[], id: string) => {
  const index = list.findIndex((item) => item.id === id);
  if (index >= 0) list.splice(index, 1);
};

const RULE_KINDS: Record<string, RuleKind | undefined> = {
  path: RuleKind.RulePath,
  name: RuleKind.RuleName,
  glob: RuleKind.RuleGlob,
  suffix: RuleKind.RuleSuffix,
  buildOutput: RuleKind.RuleBuildOutput,
};

export const DiscoveryService = {
  Volumes: () => Promise.resolve(mockDiscovery.volumes.map((v) => ({ ...v }))),
  SetVolumeIncluded: (id: string, included: boolean): Promise<void> => {
    const volume = mockDiscovery.volumes.find((v) => v.id === id);
    if (volume) volume.included = included;
    return Promise.resolve();
  },
  Roots: () => Promise.resolve([...mockDiscovery.roots]),
  AddRoot: (path: string): Promise<void> => {
    mockDiscovery.roots.push({
      id: `root-${String(mockDiscovery.roots.length + 1)}`,
      path,
      createdAt: 0,
    });
    return Promise.resolve();
  },
  RemoveRoot: (id: string): Promise<void> => {
    removeById(mockDiscovery.roots, id);
    return Promise.resolve();
  },
  Status: () => Promise.resolve({ ...mockDiscovery.status }),
  Start: (): Promise<string> => {
    mockDiscovery.status = {
      running: true,
      jobId: "job-scan",
      jobState: "running",
      progress: null,
    };
    return Promise.resolve("job-scan");
  },
  ScanFolder: (path: string): Promise<string> => {
    mockDiscovery.scanned.push(path);
    return DiscoveryService.Start();
  },
  Pause: resolveVoid,
  Resume: resolveVoid,
  Cancel: resolveVoid,
  Runs: () => Promise.resolve([...mockDiscovery.runs]),
  AddProject: (path: string): Promise<string> => {
    const id = `manual-${String(mockProjects.length + 1)}`;
    const name = path.split(/[\\/]/).pop() ?? path;
    mockProjects.push(
      mockProject({ id, name, title: name, path, source: "manual", git: null, remote: null }),
    );
    return Promise.resolve(id);
  },
  DeleteFromDisk: (id: string): Promise<void> => {
    removeById(mockProjects, id);
    return Promise.resolve();
  },
  IgnoreProject: (id: string): Promise<void> => {
    removeById(mockProjects, id);
    return Promise.resolve();
  },
  ExcludePath: (path: string): Promise<void> =>
    DiscoveryService.AddExclusion("path", path, "").then(() => undefined),
  AddExclusion: (kind: string, pattern: string, scope: string): Promise<string> => {
    if (pattern.trim() === "" || (kind === "name" && /[\\/]/.test(pattern))) {
      const cause = { code: "INVALID_ARGUMENT", params: { field: "pattern" }, retryable: false };
      return Promise.reject(new Error("INVALID_ARGUMENT", { cause }));
    }
    const id = `rule-${String(mockDiscovery.exclusions.length + 1)}`;
    mockDiscovery.exclusions.push({
      id,
      kind: RULE_KINDS[kind] ?? RuleKind.$zero,
      pattern: pattern.trim(),
      source: RuleSource.SourceUser,
      ...(scope ? { scope } : {}),
      enabled: true,
    });
    return Promise.resolve(id);
  },
  RemoveExclusion: (id: string): Promise<void> => {
    mockDiscovery.exclusions = mockDiscovery.exclusions.filter((e) => e.id !== id);
    return Promise.resolve();
  },
  SetDefaultExclusion: (kind: string, pattern: string, enabled: boolean): Promise<void> => {
    const rule = mockDiscovery.exclusions.find(
      (e) =>
        e.source !== RuleSource.SourceUser && e.kind === RULE_KINDS[kind] && e.pattern === pattern,
    );
    if (rule) rule.enabled = enabled;
    return Promise.resolve();
  },
  IgnoredPaths: () => Promise.resolve([...mockDiscovery.ignored]),
  RestoreIgnored: (key: string): Promise<string> => {
    const ignored = mockDiscovery.ignored.find((i) => i.key === key);
    mockDiscovery.ignored = mockDiscovery.ignored.filter((i) => i.key !== key);
    if (!ignored) return Promise.resolve("");
    const name = ignored.path.split(/[\\/]/).pop() ?? ignored.path;
    const id = `restored-${String(mockProjects.length + 1)}`;
    mockProjects.push(mockProject({ id, name, title: name, path: ignored.path }));
    return Promise.resolve(id);
  },
  TestExclusion: (): Promise<ExclusionTest> => Promise.resolve({ excluded: false, rule: null }),
  Exclusions: () => Promise.resolve([...mockDiscovery.exclusions]),
};

/** Builds a project summary for tests and the browser-only mode. */
export function mockProject(overrides: Partial<ProjectSummary> = {}): ProjectSummary {
  return {
    id: "p",
    name: "app",
    title: "app",
    path: "C:\\code\\app",
    description: "",
    volumeId: "vol-c",
    language: "go",
    technologies: ["go"],
    tags: [],
    source: "discovered",
    status: "active",
    favorite: false,
    isGit: true,
    createdAt: Date.now(),
    lastOpenedAt: 0,
    lastModifiedAt: 0,
    submodules: 0,
    workspace: null,
    git: {
      kind: "repository",
      branch: "main",
      detached: false,
      unborn: false,
      upstream: "origin/main",
      hasAheadBehind: true,
      ahead: 0,
      behind: 0,
      staged: 0,
      unstaged: 0,
      untracked: 0,
      conflicts: 0,
      checkedAt: Date.now(),
      errorCode: "",
      lastCommitAt: 0,
      lastCommitSubject: "",
      lastCommitAuthor: "",
    },
    remote: {
      provider: "github",
      host: "github.com",
      owner: "owner",
      repo: "app",
      github: true,
      clones: 1,
    },
    ...overrides,
  };
}

/** Projects of the simulated catalogue; reset between tests. */
export const mockProjects: ProjectSummary[] = [];

const DEFAULT_STATUSES = ["active", "missing", "volume_unavailable"];

export const ProjectsService = {
  List: (filter: ProjectFilter): Promise<ProjectPage> => {
    const text = filter.text.toLowerCase();
    const statuses = filter.statuses?.length ? filter.statuses : DEFAULT_STATUSES;
    const items = mockProjects
      .filter((p) => filter.allStatuses || statuses.includes(p.status))
      .filter((p) => !filter.favoritesOnly || p.favorite)
      .filter((p) => text === "" || `${p.title} ${p.path}`.toLowerCase().includes(text))
      .sort((a, b) => Number(b.favorite) - Number(a.favorite) || a.title.localeCompare(b.title));
    const limit = filter.limit || 1000;
    const page = items.slice(filter.offset, filter.offset + limit);
    return Promise.resolve({
      items: page,
      total: items.length,
      offset: filter.offset,
      limit,
      hasMore: filter.offset + page.length < items.length,
    });
  },
  Get: (id: string): Promise<Project> => {
    const summary = mockProjects.find((p) => p.id === id);
    if (!summary) return reject("NOT_FOUND");
    const meta = mockProjectData.metadata[id] ?? EMPTY_METADATA;
    return Promise.resolve({
      summary,
      displayName: meta.displayName,
      description: meta.description,
      notes: meta.notes,
      editor: meta.editor,
      color: meta.color,
      icon: meta.icon,
      primaryLanguage: "",
      volumeId: "",
      parentId: "",
    });
  },
  SetFavorite: (id: string, favorite: boolean): Promise<void> => {
    const project = mockProjects.find((p) => p.id === id);
    if (project) project.favorite = favorite;
    return Promise.resolve();
  },
  SetFavorites: (ids: string[], favorite: boolean): Promise<void> => {
    for (const p of mockProjects) if (ids.includes(p.id)) p.favorite = favorite;
    return Promise.resolve();
  },
  Update: (id: string, metadata: ProjectMetadata): Promise<void> => {
    const project = mockProjects.find((p) => p.id === id);
    if (!project) return reject("NOT_FOUND");
    mockProjectData.metadata[id] = { ...metadata };
    project.title = metadata.displayName.trim() || project.name;
    return Promise.resolve();
  },
  SetStatus: (ids: string[], status: string): Promise<void> => {
    for (const p of mockProjects) if (ids.includes(p.id)) p.status = status;
    return Promise.resolve();
  },
  Remove: (ids: string[], forget: boolean): Promise<void> => {
    for (const id of ids) {
      const p = mockProjects.find((x) => x.id === id);
      if (p && forget) {
        mockDiscovery.ignored.push({
          key: p.path.toLowerCase(),
          path: p.path,
          reason: "removed_by_user",
          createdAt: 0,
        });
      }
      removeById(mockProjects, id);
    }
    return Promise.resolve();
  },
  Relocate: (id: string, path: string): Promise<void> => {
    const project = mockProjects.find((p) => p.id === id);
    if (!project) return reject("NOT_FOUND");
    project.path = path;
    project.status = "active";
    return Promise.resolve();
  },
  Open: (id: string, target: string): Promise<void> => {
    const project = mockProjects.find((p) => p.id === id);
    if (!project) return reject("NOT_FOUND");
    if (target === "editor" && mockProjectData.editors.length === 0)
      return reject("EDITOR_NOT_FOUND");
    mockProjectData.opened.push({ id, target });
    project.lastOpenedAt = Date.now();
    (mockProjectData.activity[id] ??= []).unshift({
      id: `act-${String(Date.now())}`,
      kind: "opened",
      params: {
        target,
        ...(target === "editor" ? { editor: mockProjectData.editors[0]?.name ?? "" } : {}),
      },
      occurredAt: Date.now(),
    });
    return Promise.resolve();
  },
  Activity: (id: string): Promise<ProjectActivity[]> =>
    Promise.resolve([...(mockProjectData.activity[id] ?? [])]),
  Editors: (): Promise<Editor[]> => Promise.resolve([...mockProjectData.editors]),
  Tags: (): Promise<Tag[]> =>
    Promise.resolve(
      mockProjectData.tags.map((tag) => ({
        ...tag,
        projects: mockProjects.filter((p) => (p.tags ?? []).some((t) => t.id === tag.id)).length,
      })),
    ),
  CreateTag: (name: string, color: string, ids: string[]): Promise<Tag> => {
    const clean = name.trim();
    if (clean === "") return reject("INVALID_ARGUMENT");
    let tag = mockProjectData.tags.find((t) => t.name.toLowerCase() === clean.toLowerCase());
    if (!tag) {
      tag = {
        id: `tag-${String(mockProjectData.tags.length + 1)}`,
        name: clean,
        color,
        projects: 0,
      };
      mockProjectData.tags.push(tag);
    }
    const created = tag;
    for (const p of mockProjects) {
      if (ids.includes(p.id) && !(p.tags ?? []).some((t) => t.id === created.id)) {
        p.tags = [...(p.tags ?? []), { id: created.id, name: created.name, color: created.color }];
      }
    }
    return Promise.resolve({ ...created });
  },
  UpdateTag: (id: string, name: string, color: string): Promise<void> => {
    const tag = mockProjectData.tags.find((t) => t.id === id);
    if (!tag) return reject("NOT_FOUND");
    if (
      mockProjectData.tags.some((t) => t.id !== id && t.name.toLowerCase() === name.toLowerCase())
    ) {
      return reject("TAG_NAME_TAKEN", { name });
    }
    tag.name = name;
    tag.color = color;
    for (const p of mockProjects)
      p.tags = (p.tags ?? []).map((t) => (t.id === id ? { id, name, color } : t));
    return Promise.resolve();
  },
  DeleteTag: (id: string): Promise<void> => {
    mockProjectData.tags = mockProjectData.tags.filter((t) => t.id !== id);
    for (const p of mockProjects) p.tags = (p.tags ?? []).filter((t) => t.id !== id);
    return Promise.resolve();
  },
  MergeTags: (source: string, target: string): Promise<void> => {
    const into = mockProjectData.tags.find((t) => t.id === target);
    if (!into) return reject("NOT_FOUND");
    for (const p of mockProjects) {
      if ((p.tags ?? []).some((t) => t.id === source)) {
        p.tags = [
          ...(p.tags ?? []).filter((t) => t.id !== source && t.id !== target),
          { id: into.id, name: into.name, color: into.color },
        ];
      }
    }
    mockProjectData.tags = mockProjectData.tags.filter((t) => t.id !== source);
    return Promise.resolve();
  },
  SetTag: (ids: string[], tagId: string, add: boolean): Promise<void> => {
    const tag = mockProjectData.tags.find((t) => t.id === tagId);
    if (!tag) return reject("NOT_FOUND");
    for (const p of mockProjects) {
      if (!ids.includes(p.id)) continue;
      const others = (p.tags ?? []).filter((t) => t.id !== tagId);
      p.tags = add ? [...others, { id: tag.id, name: tag.name, color: tag.color }] : others;
    }
    return Promise.resolve();
  },
  OpenFile: (id: string, path: string): Promise<void> => {
    mockProjectData.openedFiles.push({ id, path });
    return Promise.resolve();
  },
};

function reject<T>(code: string, params: Record<string, string> = {}): Promise<T> {
  return Promise.reject(new Error(code, { cause: { code, params, retryable: false } }));
}

const EMPTY_METADATA: ProjectMetadata = {
  displayName: "",
  description: "",
  notes: "",
  editor: "",
  color: "",
  icon: "",
};

/** Editable data of the simulated catalogue; reset between tests. */
export const mockProjectData: {
  metadata: Record<string, ProjectMetadata>;
  tags: Tag[];
  editors: Editor[];
  activity: Record<string, ProjectActivity[]>;
  opened: { id: string; target: string }[];
  openedFiles: { id: string; path: string }[];
} = emptyProjectData();

function emptyProjectData(): typeof mockProjectData {
  return {
    metadata: {},
    tags: [],
    editors: [
      { id: "vscode", name: "Visual Studio Code", kind: "vscode", default: true },
      { id: "jetbrains:goland", name: "GoLand", kind: "jetbrains", default: false },
    ],
    activity: {},
    opened: [],
    openedFiles: [],
  };
}

/** State of the simulated Git module; reset between tests. */
export const mockGit: { info: GitInfo } = { info: availableGit() };

function availableGit(): GitInfo {
  return { available: true, version: "2.52.0", minimum: "2.30.0", errorCode: "" };
}

/** A simulated repository: the same one answers for every project. */
export interface MockRepo {
  branch: string;
  upstream: string;
  ahead: number;
  behind: number;
  entries: GitEntry[];
  commits: GitCommit[];
  branches: GitBranch[];
  stashes: GitStash[];
  identity: { name: string; email: string };
  fetchedAt: number;
  operation: string;
  remotes: { name: string; fetchUrl: string; pushUrl: string }[];
  /** Codes returned by the next calls of a method (tests). */
  failures: Record<string, { code: string; params?: Record<string, string> }>;
  calls: { method: string; args: unknown[] }[];
}

function mockCommit(n: number, subject: string): GitCommit {
  return {
    hash: n.toString(16).padStart(40, "a"),
    parents: n > 1 ? [(n - 1).toString(16).padStart(40, "a")] : [],
    authorName: "Ada",
    authorEmail: "ada@example.com",
    authorTime: Date.UTC(2026, 11, 1) + n * 3_600_000,
    subject,
    refs: [],
  };
}

function emptyRepo(): MockRepo {
  return {
    branch: "main",
    upstream: "origin/main",
    ahead: 0,
    behind: 0,
    entries: [],
    commits: [mockCommit(2, "Add the README"), mockCommit(1, "Initial commit")],
    branches: [
      {
        name: "main",
        remote: false,
        current: true,
        commit: "",
        upstream: "origin/main",
        upstreamGone: false,
        hasAheadBehind: true,
        ahead: 0,
        behind: 0,
        date: Date.UTC(2026, 11, 1),
        author: "Ada",
        subject: "Add the README",
      },
      {
        name: "origin/main",
        remote: true,
        current: false,
        commit: "",
        upstream: "",
        upstreamGone: false,
        hasAheadBehind: false,
        ahead: 0,
        behind: 0,
        date: Date.UTC(2026, 11, 1),
        author: "Ada",
        subject: "Add the README",
      },
    ],
    stashes: [],
    identity: { name: "Ada", email: "ada@example.com" },
    fetchedAt: 0,
    operation: "",
    remotes: [{ name: "origin", fetchUrl: "https://github.com/me/nexora.git", pushUrl: "" }],
    failures: {},
    calls: [],
  };
}

export const mockRepo: MockRepo = emptyRepo();

/** A branch to copy from (the first one, or the default main). */
function baseBranch(): GitBranch {
  const [first] = mockRepo.branches.length > 0 ? mockRepo.branches : emptyRepo().branches;
  if (!first) throw new Error("no branch");
  return first;
}

/** A changed file of the simulated repository. */
export function mockEntry(
  path: string,
  side: "staged" | "unstaged" | "untracked" | "conflict" = "unstaged",
): GitEntry {
  const staged = side === "staged";
  const untracked = side === "untracked";
  const conflict = side === "conflict";
  return {
    kind: untracked ? "untracked" : conflict ? "unmerged" : "changed",
    path,
    origPath: "",
    index: staged ? "M" : conflict ? "U" : ".",
    worktree: staged ? "." : conflict ? "U" : untracked ? "." : "M",
    staged,
    unstaged: !staged && !untracked,
    submodule: false,
  };
}

function gitStatus(): GitStatus {
  const r = mockRepo;
  const count = (f: (e: GitEntry) => boolean) => r.entries.filter(f).length;
  return {
    head: {
      branch: r.branch,
      commit: r.commits[0]?.hash ?? "",
      detached: false,
      unborn: r.commits.length === 0,
    },
    upstream: r.upstream,
    hasAheadBehind: r.upstream !== "",
    ahead: r.ahead,
    behind: r.behind,
    staged: count((e) => e.staged),
    unstaged: count((e) => e.unstaged && e.kind !== "unmerged"),
    untracked: count((e) => e.kind === "untracked"),
    conflicts: count((e) => e.kind === "unmerged"),
    entries: r.entries.map((e) => ({ ...e })),
    truncated: false,
  };
}

/** Records the call and fails when a failure was planned for method. */
function gitCall<T>(method: string, args: unknown[], fn: () => T, projectId = ""): Promise<T> {
  mockRepo.calls.push({ method, args });
  const failure = mockRepo.failures[method];
  if (failure) {
    Reflect.deleteProperty(mockRepo.failures, method);
    return reject(failure.code, failure.params);
  }
  const result = fn();
  if (projectId !== "") {
    mockEmit("git.operationCompleted", { projectId, operation: method, ok: true, code: "" });
  }
  return Promise.resolve(result);
}

function setStaged(paths: string[], staged: boolean) {
  for (const e of mockRepo.entries) {
    if (!paths.includes(e.path) || e.kind === "unmerged") continue;
    if (staged) {
      e.staged = true;
      e.unstaged = false;
      e.index = e.kind === "untracked" ? "A" : "M";
      e.worktree = ".";
      e.kind = "changed";
    } else if (e.index === "A") {
      Object.assign(e, mockEntry(e.path, "untracked"));
    } else {
      Object.assign(e, mockEntry(e.path, "unstaged"));
    }
  }
}

const sampleDiff = (path: string, status: string): GitFileDiff => ({
  path,
  oldPath: path,
  status,
  oldMode: "",
  newMode: "",
  binary: path.endsWith(".png"),
  similarity: 0,
  additions: 1,
  deletions: 1,
  hunks: path.endsWith(".png")
    ? []
    : [
        {
          header: "@@ -1,2 +1,2 @@",
          oldStart: 1,
          newStart: 1,
          lines: [
            { kind: "context", text: "package main", old: 1, new: 1, noNewline: false },
            { kind: "deleted", text: "const a = 1", old: 2, new: 0, noNewline: false },
            { kind: "added", text: "const a = 2", old: 0, new: 2, noNewline: false },
          ],
        },
      ],
});

export const GitService = {
  Info: (): Promise<GitInfo> => Promise.resolve({ ...mockGit.info }),
  Status: (): Promise<GitStatus> => Promise.resolve(gitStatus()),
  Refresh: (): Promise<string> => Promise.resolve("job-git"),
  RequestStatuses: (ids: string[] | null): Promise<void> =>
    gitCall("RequestStatuses", [ids], () => undefined),
  Details: (projectId: string): Promise<GitDetails> =>
    gitCall("Details", [projectId], () => ({
      status: gitStatus(),
      operation: mockRepo.operation,
      fetchedAt: mockRepo.fetchedAt,
      lastCommit: mockRepo.commits[0] ?? null,
      identityName: mockRepo.identity.name,
      identityEmail: mockRepo.identity.email,
      remotes: mockRepo.remotes,
      protected: mockRepo.branch === "main",
      trackedFiles: 120,
      gitBytes: 1_048_576,
      large: false,
    })),
  Diff: (projectId: string, req: GitDiffRequest): Promise<GitDiff> =>
    gitCall("Diff", [projectId, req], () => ({
      file: sampleDiff(req.path, req.side === "untracked" ? "added" : "modified"),
      tooLarge: false,
      size: 120,
    })),
  Images: (): Promise<GitImages> => Promise.resolve({ before: "", after: "" }),
  Stage: (projectId: string, paths: string[] | null): Promise<void> =>
    gitCall(
      "Stage",
      [projectId, paths],
      () => {
        setStaged(paths ?? [], true);
      },
      projectId,
    ),
  StageAll: (projectId: string): Promise<void> =>
    gitCall(
      "StageAll",
      [projectId],
      () => {
        setStaged(
          mockRepo.entries.map((e) => e.path),
          true,
        );
      },
      projectId,
    ),
  Unstage: (projectId: string, paths: string[] | null): Promise<void> =>
    gitCall(
      "Unstage",
      [projectId, paths],
      () => {
        setStaged(paths ?? [], false);
      },
      projectId,
    ),
  Discard: (
    projectId: string,
    tracked: string[] | null,
    untracked: string[] | null,
    permanent: boolean,
  ): Promise<void> =>
    gitCall(
      "Discard",
      [projectId, tracked, untracked, permanent],
      () => {
        const gone = [...(tracked ?? []), ...(untracked ?? [])];
        mockRepo.entries = mockRepo.entries.filter((e) => !gone.includes(e.path) || e.staged);
      },
      projectId,
    ),
  Commit: (projectId: string, message: string, amend: boolean): Promise<string> =>
    gitCall(
      "Commit",
      [projectId, message, amend],
      () => {
        if (!amend && !mockRepo.entries.some((e) => e.staged)) return "";
        const commit = mockCommit(mockRepo.commits.length + 1, message.split("\n")[0] ?? "");
        if (amend) mockRepo.commits.shift();
        mockRepo.commits.unshift(commit);
        mockRepo.entries = mockRepo.entries.filter((e) => !e.staged);
        mockRepo.ahead += 1;
        return commit.hash;
      },
      projectId,
    ),
  CommitWarnings: (): Promise<GitWarning[]> =>
    Promise.resolve(
      mockRepo.entries
        .filter((e) => e.staged && (e.path.endsWith(".env") || e.path.endsWith(".pem")))
        .map((e) => ({ path: e.path, reason: "secret", size: 0 })),
    ),
  SetIdentity: (projectId: string, name: string, email: string, global: boolean): Promise<void> =>
    gitCall(
      "SetIdentity",
      [projectId, name, email, global],
      () => {
        mockRepo.identity = { name, email };
      },
      projectId,
    ),
  Fetch: (projectId: string, remote: string): Promise<void> =>
    gitCall(
      "Fetch",
      [projectId, remote],
      () => {
        mockRepo.fetchedAt = Date.now();
      },
      projectId,
    ),
  FetchMany: (ids: string[] | null): Promise<string> =>
    gitCall("FetchMany", [ids], () => "job-fetch"),
  Pull: (projectId: string, autostash: boolean): Promise<void> =>
    gitCall(
      "Pull",
      [projectId, autostash],
      () => {
        mockRepo.behind = 0;
      },
      projectId,
    ),
  Push: (projectId: string, req: GitPushRequest): Promise<void> =>
    gitCall(
      "Push",
      [projectId, req],
      () => {
        if (req.setUpstream) mockRepo.upstream = `origin/${mockRepo.branch}`;
        mockRepo.ahead = 0;
      },
      projectId,
    ),
  Branches: (projectId: string): Promise<GitBranch[]> =>
    gitCall("Branches", [projectId], () =>
      mockRepo.branches.map((b) => ({ ...b, current: !b.remote && b.name === mockRepo.branch })),
    ),
  Switch: (projectId: string, branch: string, remote: boolean, stash: boolean): Promise<void> =>
    gitCall(
      "Switch",
      [projectId, branch, remote, stash],
      () => {
        const name = remote ? branch.slice(branch.indexOf("/") + 1) : branch;
        if (remote && !mockRepo.branches.some((b) => !b.remote && b.name === name)) {
          mockRepo.branches.push({ ...baseBranch(), name, upstream: branch });
        }
        mockRepo.branch = name;
      },
      projectId,
    ),
  CreateBranch: (
    projectId: string,
    name: string,
    start: string,
    checkout: boolean,
  ): Promise<void> =>
    gitCall(
      "CreateBranch",
      [projectId, name, start, checkout],
      () => {
        mockRepo.branches.push({
          ...baseBranch(),
          name,
          upstream: "",
          hasAheadBehind: false,
        });
        if (checkout) mockRepo.branch = name;
      },
      projectId,
    ),
  DeleteBranch: (projectId: string, name: string, force: boolean): Promise<void> =>
    gitCall(
      "DeleteBranch",
      [projectId, name, force],
      () => {
        mockRepo.branches = mockRepo.branches.filter((b) => b.remote || b.name !== name);
      },
      projectId,
    ),
  DeleteRemoteBranch: (projectId: string, remoteBranch: string): Promise<void> =>
    gitCall(
      "DeleteRemoteBranch",
      [projectId, remoteBranch],
      () => {
        mockRepo.branches = mockRepo.branches.filter((b) => !b.remote || b.name !== remoteBranch);
      },
      projectId,
    ),
  RenameBranch: (projectId: string, from: string, to: string): Promise<void> =>
    gitCall(
      "RenameBranch",
      [projectId, from, to],
      () => {
        for (const b of mockRepo.branches) if (!b.remote && b.name === from) b.name = to;
        if (mockRepo.branch === from) mockRepo.branch = to;
      },
      projectId,
    ),
  Log: (projectId: string, req: GitLogRequest): Promise<GitCommit[]> =>
    gitCall("Log", [projectId, req], () => {
      const search = req.search.toLowerCase();
      const list = mockRepo.commits.filter(
        (c) =>
          search === "" || c.subject.toLowerCase().includes(search) || c.hash.startsWith(search),
      );
      return list.slice(req.skip, req.skip + (req.max || 500));
    }),
  CommitDetail: (projectId: string, hash: string): Promise<GitCommitDetail> =>
    gitCall("CommitDetail", [projectId, hash], () => ({
      commit: mockRepo.commits.find((c) => c.hash === hash) ?? mockCommit(1, "?"),
      files: [sampleDiff("main.go", "modified")],
      truncated: false,
    })),
  Stashes: (projectId: string): Promise<GitStash[]> =>
    gitCall("Stashes", [projectId], () => mockRepo.stashes.map((s, index) => ({ ...s, index }))),
  StashPush: (projectId: string, req: GitStashRequest): Promise<void> =>
    gitCall(
      "StashPush",
      [projectId, req],
      () => {
        mockRepo.stashes.unshift({
          index: 0,
          commit: "f".repeat(40),
          date: Date.now(),
          message: `On ${mockRepo.branch}: ${req.message}`,
        });
        mockRepo.entries = [];
      },
      projectId,
    ),
  StashDiff: (projectId: string, index: number): Promise<GitFileDiff[]> =>
    gitCall("StashDiff", [projectId, index], () => [sampleDiff("main.go", "modified")]),
  StashApply: (projectId: string, index: number, pop: boolean): Promise<void> =>
    gitCall(
      "StashApply",
      [projectId, index, pop],
      () => {
        if (pop) mockRepo.stashes.splice(index, 1);
      },
      projectId,
    ),
  UndoCommit: (projectId: string): Promise<void> =>
    gitCall(
      "UndoCommit",
      [projectId],
      () => {
        mockRepo.commits.shift();
        mockRepo.ahead = Math.max(0, mockRepo.ahead - 1);
      },
      projectId,
    ),
  CherryPick: (projectId: string, hash: string): Promise<void> =>
    gitCall("CherryPick", [projectId, hash], () => undefined, projectId),
  Revert: (projectId: string, hash: string): Promise<void> =>
    gitCall("Revert", [projectId, hash], () => undefined, projectId),
  CreateTag: (projectId: string, name: string, hash: string, message: string): Promise<void> =>
    gitCall("CreateTag", [projectId, name, hash, message], () => undefined, projectId),
  Merge: (projectId: string, branch: string, squash: boolean): Promise<void> =>
    gitCall("Merge", [projectId, branch, squash], () => undefined, projectId),
  Rebase: (projectId: string, onto: string): Promise<void> =>
    gitCall("Rebase", [projectId, onto], () => undefined, projectId),
  ContinueOperation: (projectId: string, abort: boolean): Promise<void> =>
    gitCall(
      "ContinueOperation",
      [projectId, abort],
      () => {
        mockRepo.operation = "";
      },
      projectId,
    ),
  ResolveConflict: (projectId: string, path: string, side: string): Promise<void> =>
    gitCall(
      "ResolveConflict",
      [projectId, path, side],
      () => {
        setStaged([path], true);
        for (const e of mockRepo.entries)
          if (e.path === path) Object.assign(e, mockEntry(path, "staged"));
      },
      projectId,
    ),
  Ignore: (projectId: string, pattern: string): Promise<void> =>
    gitCall("Ignore", [projectId, pattern], () => undefined, projectId),
  CompareBranches: (projectId: string, base: string, head: string): Promise<GitBranchComparison> =>
    gitCall("CompareBranches", [projectId, base, head], () => ({
      ahead: 1,
      behind: 2,
      commits: mockRepo.commits.slice(0, 1),
      files: [sampleDiff("main.go", "modified")],
    })),
  LeftChanges: (projectId: string): Promise<number> =>
    gitCall("LeftChanges", [projectId], () =>
      mockRepo.stashes.findIndex((s) =>
        s.message.endsWith(`NEXORA: changes left on ${mockRepo.branch}`),
      ),
    ),
  StashDrop: (projectId: string, index: number): Promise<void> =>
    gitCall(
      "StashDrop",
      [projectId, index],
      () => {
        mockRepo.stashes.splice(index, 1);
      },
      projectId,
    ),
};

// GitHub: a simulated account and the repositories linked to GitHub.

export interface MockGitHub {
  account: GitHubAccount | null;
  deviceFlow: boolean;
  online: boolean;
  repos: GitHubRepo[];
  localOnly: number;
  userRepos: GitHubRemoteRepo[];
  calls: { method: string; args: unknown[] }[];
  failures: Record<string, { code: string; params?: Record<string, string> }>;
}

function emptyGitHub(): MockGitHub {
  return {
    account: null,
    deviceFlow: true,
    online: true,
    repos: [],
    localOnly: 0,
    userRepos: [],
    calls: [],
    failures: {},
  };
}

export const mockGitHub: MockGitHub = emptyGitHub();

/** A GitHub repository linked to a local project. */
export function mockGitHubRepo(overrides: Partial<GitHubRepo> = {}): GitHubRepo {
  return {
    projectId: "0190a000-0000-7000-8000-000000000001",
    title: "nexora",
    path: "C:\\code\\nexora",
    volumeId: "vol-c",
    projectStatus: "active",
    owner: "me",
    name: "nexora",
    remote: "origin",
    remoteUrl: "https://github.com/me/nexora.git",
    level: 3,
    access: "accessible",
    fullName: "me/nexora",
    description: "Developer control center",
    visibility: "public",
    defaultBranch: "main",
    fork: false,
    parent: "",
    archived: false,
    stars: 3,
    canPush: true,
    renamedTo: "",
    htmlUrl: "https://github.com/me/nexora",
    pushedAt: Date.UTC(2026, 11, 1),
    checkedAt: Date.now(),
    branch: "main",
    upstream: "origin/main",
    detached: false,
    ahead: 0,
    behind: 0,
    hasAheadBehind: true,
    changes: 0,
    lastCommitAt: Date.UTC(2026, 11, 1),
    lastCommitSubject: "Add the README",
    fetchedAt: Date.now() - 60_000,
    sync: "SYNCED",
    syncSource: "github",
    verifiedAt: Date.now() - 60_000,
    remoteBehind: 0,
    remoteChanged: false,
    clones: 1,
    ...overrides,
  };
}

/** The account connected by the mock login. */
export function mockGitHubAccount(): GitHubAccount {
  return {
    id: "7",
    login: "ada",
    name: "Ada",
    avatarUrl: "",
    scopes: ["repo", "read:org", "user:email"],
    method: "device",
    status: "connected",
    checkedAt: Date.now(),
  };
}

function ghCall<T>(method: string, args: unknown[], fn: () => T): Promise<T> {
  mockGitHub.calls.push({ method, args });
  const failure = mockGitHub.failures[method];
  if (failure) {
    Reflect.deleteProperty(mockGitHub.failures, method);
    return reject(failure.code, failure.params);
  }
  return Promise.resolve(fn());
}

export const GitHubService = {
  Status: (): Promise<GitHubStatus> =>
    Promise.resolve({
      account: mockGitHub.account,
      deviceFlow: mockGitHub.deviceFlow,
      online: mockGitHub.online,
      rate: { limit: 5000, remaining: 4800, reset: Date.now() + 3_600_000, pausedUntil: 0 },
      baseScopes: ["repo", "read:org", "user:email"],
      extraScopes: ["workflow", "delete_repo", "gist", "notifications"],
    }),
  LoginWithToken: (token: string): Promise<GitHubAccount> => {
    if (token !== "ghp-valid") {
      mockGitHub.calls.push({ method: "LoginWithToken", args: ["***"] });
      return reject("GITHUB_TOKEN_INVALID");
    }
    return ghCall("LoginWithToken", ["***"], () => {
      mockGitHub.account = { ...mockGitHubAccount(), method: "pat" };
      return mockGitHub.account;
    });
  },
  DeviceStart: (extra: string[] | null): Promise<GitHubDevice> =>
    ghCall("DeviceStart", [extra], () => ({
      id: "device-1",
      userCode: "ABCD-1234",
      verificationUri: "https://github.com/login/device",
      expiresAt: Date.now() + 900_000,
    })),
  DeviceWait: (id: string): Promise<GitHubAccount> =>
    ghCall("DeviceWait", [id], () => {
      mockGitHub.account = mockGitHubAccount();
      return mockGitHub.account;
    }),
  DeviceCancel: (id: string): Promise<void> => ghCall("DeviceCancel", [id], () => undefined),
  Logout: (): Promise<void> =>
    ghCall("Logout", [], () => {
      mockGitHub.account = null;
    }),
  Repositories: (): Promise<GitHubRepositories> =>
    ghCall("Repositories", [], () => ({
      items: mockGitHub.repos.map((r) => ({ ...r })),
      localOnly: mockGitHub.localOnly,
      connected: mockGitHub.account !== null,
    })),
  Project: (projectId: string): Promise<GitHubRepo> => {
    const repo = mockGitHub.repos.find((r) => r.projectId === projectId);
    return repo ? Promise.resolve({ ...repo }) : reject("NOT_FOUND");
  },
  Refresh: (projectId: string): Promise<GitHubRepo> =>
    ghCall(
      "Refresh",
      [projectId],
      () => mockGitHub.repos.find((r) => r.projectId === projectId) ?? mockGitHubRepo(),
    ),
  RefreshAll: (): Promise<string> => ghCall("RefreshAll", [], () => "job-github"),
  UserRepositories: (force: boolean): Promise<GitHubRemoteRepo[]> =>
    ghCall("UserRepositories", [force], () => mockGitHub.userRepos),
  Organizations: (): Promise<GitHubOrg[]> =>
    ghCall("Organizations", [], () => [{ login: "acme", avatarUrl: "" }]),
  Clone: (url: string, parent: string, name: string): Promise<string> =>
    ghCall("Clone", [url, parent, name], () => "cloned-id"),
  CreateRepository: (req: GitHubCreateRequest): Promise<string> =>
    ghCall("CreateRepository", [req], () => "created-id"),
  Publish: (projectId: string, req: GitHubPublishRequest): Promise<void> =>
    ghCall("Publish", [projectId, req], () => undefined),
  Fork: (projectId: string, org: string): Promise<void> =>
    ghCall("Fork", [projectId, org], () => undefined),
  SyncFork: (projectId: string): Promise<void> => ghCall("SyncFork", [projectId], () => undefined),
  UpdateRemoteURL: (projectId: string): Promise<void> =>
    ghCall("UpdateRemoteURL", [projectId], () => undefined),
  Collaborators: (projectId: string): Promise<GitHubCollaborator[]> =>
    ghCall("Collaborators", [projectId], () => [
      { login: "grace", email: "9+grace@users.noreply.github.com" },
    ]),
  Attribution: (projectId: string): Promise<GitHubAttribution> =>
    ghCall("Attribution", [projectId], () => ({
      connected: mockGitHub.account !== null,
      identityEmail: mockRepo.identity.email,
      accountEmails: ["ada@example.com"],
      noReply: "7+ada@users.noreply.github.com",
      matches: ["ada@example.com", "7+ada@users.noreply.github.com"].includes(
        mockRepo.identity.email,
      ),
    })),
};

/** Native dialogs: the folder picker returns mockDiscovery.pickedFolder. */
export const Dialogs = {
  OpenFile: (): Promise<string> => Promise.resolve(mockDiscovery.pickedFolder),
};

// Terminal: sessions run in memory; the stream echoes what is typed.

const encoder = new TextEncoder();

function emptyTerminal() {
  return {
    shells: [
      {
        id: "pwsh",
        kind: "pwsh",
        path: "C:\\pwsh.exe",
        version: "7.4.6",
        distro: "",
        default: true,
        errorCode: "",
      },
      {
        id: "cmd",
        kind: "cmd",
        path: "C:\\cmd.exe",
        version: "",
        distro: "",
        default: false,
        errorCode: "",
      },
      {
        id: "wsl:Ubuntu",
        kind: "wsl",
        path: "C:\\wsl.exe",
        version: "",
        distro: "Ubuntu",
        default: false,
        errorCode: "",
      },
    ] as TerminalShell[],
    sessions: [] as TerminalSession[],
    /** Frames received from the frontend, per session. */
    received: [] as Uint8Array[],
    sockets: [] as MockTerminalSocket[],
    clipboard: "",
    openedLinks: [] as string[],
    openedPaths: [] as { path: string; line: number; column: number }[],
    /** Program running in a session (activity). */
    busy: {} as Record<string, string>,
    profiles: [] as TerminalProfile[],
    commands: [] as TerminalCommand[],
    history: [] as TerminalHistoryEntry[],
    /** Saved layout and its terminals (restoration). */
    layout: "",
    saved: [] as TerminalSavedSession[],
    restore: true,
    restoreContent: true,
    calls: [] as { method: string; args: unknown[] }[],
    closeConfirmed: false,
  };
}

export const mockTerminal = emptyTerminal();

/** Frame of the terminal stream (see internal/terminal/session.go). */
export function mockFrame(kind: string, payload: Uint8Array | string = ""): ArrayBuffer {
  const body = typeof payload === "string" ? encoder.encode(payload) : payload;
  const frame = new Uint8Array(body.length + 1);
  frame[0] = kind.charCodeAt(0);
  frame.set(body, 1);
  return frame.buffer;
}

/** Exit frame carrying code. */
export function mockExitFrame(code: number): ArrayBuffer {
  const frame = new Uint8Array(5);
  frame[0] = "x".charCodeAt(0);
  new DataView(frame.buffer).setInt32(1, code, true);
  return frame.buffer;
}

export class MockTerminalSocket {
  binaryType: "arraybuffer" | "blob" = "arraybuffer";
  readyState = 0;
  sessionId = "";
  onopen: ((event: Event) => void) | null = null;
  onmessage: ((event: MessageEvent) => void) | null = null;
  onclose: ((event: CloseEvent) => void) | null = null;

  constructor() {
    mockTerminal.sockets.push(this);
    queueMicrotask(() => {
      this.readyState = 1;
      this.onopen?.(new Event("open"));
    });
  }

  /** Delivers a frame to the frontend. */
  push(frame: ArrayBuffer): void {
    this.onmessage?.(new MessageEvent("message", { data: frame }));
  }

  send(data: Uint8Array): void {
    mockTerminal.received.push(data);
    const kind = String.fromCharCode(data[0] ?? 0);
    const body = data.slice(1);
    if (kind === "o" || kind === "r") {
      this.sessionId = new TextDecoder().decode(body);
      const session = mockTerminal.sessions.find((s) => s.id === this.sessionId);
      queueMicrotask(() => {
        if (!session) this.push(mockFrame("g"));
        else if (session.exited) this.push(mockExitFrame(session.exitCode));
        else this.push(mockFrame("d", "NEXORA (web)\r\n> "));
      });
    } else if (kind === "i") {
      const text = new TextDecoder().decode(body).replaceAll("\r", "\r\n> ");
      queueMicrotask(() => {
        this.push(mockFrame("d", text));
      });
    }
  }

  close(): void {
    this.readyState = 3;
    this.onclose?.(new CloseEvent("close"));
  }
}

let mockSessionCount = 0;

function reject2<T>(code: string, params: Record<string, string> = {}): Promise<T> {
  return Promise.reject(new Error(code, { cause: { code, params, retryable: false } }));
}

/** Opens a simulated session. */
function mockOpen(opts: {
  shellId: string;
  projectId: string;
  profileId?: string;
  title?: string;
  commandId?: string;
  runsCommand?: boolean;
  dir?: string;
}): Promise<TerminalSession> {
  const usable = mockTerminal.shells.filter((sh) => sh.errorCode === "");
  const shell =
    mockTerminal.shells.find((sh) => sh.id === opts.shellId) ??
    (opts.shellId === "" ? (usable.find((sh) => sh.default) ?? usable[0]) : undefined);
  const project = mockProjects.find((pr) => pr.id === opts.projectId);
  if (opts.projectId !== "" && !project) return reject2("NOT_FOUND", { project: opts.projectId });
  if (!shell) return reject2("NOT_FOUND", { shell: opts.shellId });
  mockSessionCount += 1;
  const session: TerminalSession = {
    id: `session-${String(mockSessionCount)}`,
    shellId: shell.id,
    shellKind: shell.kind,
    dir: opts.dir ?? project?.path ?? "C:\\Users\\me",
    createdAt: Date.now(),
    exited: false,
    exitCode: 0,
    title: opts.title ?? "",
    projectId: opts.projectId,
    profileId: opts.profileId ?? "",
    commandId: opts.commandId ?? "",
    runsCommand: opts.runsCommand ?? false,
  };
  mockTerminal.sessions.push(session);
  return Promise.resolve(session);
}

function tcall(method: string, args: unknown[]): void {
  mockTerminal.calls.push({ method, args });
}

export const TerminalService = {
  Shells: (): Promise<TerminalShell[]> => Promise.resolve([...mockTerminal.shells]),
  Start: (shellId: string, projectId = ""): Promise<TerminalSession> =>
    mockOpen({ shellId, projectId }),
  Open: (req: TerminalOpenRequest): Promise<TerminalSession> => {
    tcall("Open", [req]);
    const profile = mockTerminal.profiles.find((pr) => pr.id === req.profileId);
    return mockOpen({
      shellId: req.shellId !== "" ? req.shellId : (profile?.shellId ?? ""),
      projectId: req.projectId,
      profileId: req.profileId,
      title: req.title !== "" ? req.title : (profile?.name ?? ""),
    });
  },
  Sessions: (): Promise<TerminalSession[]> => Promise.resolve([...mockTerminal.sessions]),
  Resize: (): Promise<void> => Promise.resolve(),
  OpenPath: (_id: string, path: string, line: number, column: number): Promise<void> => {
    mockTerminal.openedPaths.push({ path, line, column });
    return Promise.resolve();
  },
  Close: (id: string): Promise<void> => {
    tcall("Close", [id]);
    const index = mockTerminal.sessions.findIndex((x) => x.id === id);
    if (index >= 0) mockTerminal.sessions.splice(index, 1);
    return Promise.resolve();
  },
  Rename: (id: string, title: string): Promise<void> => {
    tcall("Rename", [id, title]);
    const session = mockTerminal.sessions.find((x) => x.id === id);
    if (session) session.title = title;
    return Promise.resolve();
  },
  Activity: (): Promise<TerminalActivity[]> =>
    Promise.resolve(
      mockTerminal.sessions.map((x) => ({
        id: x.id,
        busy: x.id in mockTerminal.busy,
        program: mockTerminal.busy[x.id] ?? "",
      })),
    ),
  ConfirmClose: (): Promise<void> => {
    mockTerminal.closeConfirmed = true;
    return Promise.resolve();
  },
  Profiles: (projectId: string): Promise<TerminalProfile[]> =>
    Promise.resolve(
      mockTerminal.profiles.filter((pr) => pr.projectId === "" || pr.projectId === projectId),
    ),
  SaveProfile: (profile: TerminalProfile): Promise<TerminalProfile> => {
    tcall("SaveProfile", [profile]);
    if (profile.name.trim() === "") return reject2("INVALID_ARGUMENT", { field: "name" });
    const old = mockTerminal.profiles.find((pr) => pr.id === profile.id);
    const saved: TerminalProfile = {
      ...profile,
      id: profile.id || `profile-${String(mockTerminal.profiles.length + 1)}`,
      approved: old !== undefined && old.approved && old.startup === profile.startup,
    };
    mockTerminal.profiles = old
      ? mockTerminal.profiles.map((pr) => (pr.id === saved.id ? saved : pr))
      : [...mockTerminal.profiles, saved];
    return Promise.resolve(saved);
  },
  DuplicateProfile: (id: string, name: string): Promise<TerminalProfile> => {
    const old = mockTerminal.profiles.find((pr) => pr.id === id);
    if (!old) return reject2("NOT_FOUND");
    return TerminalService.SaveProfile({ ...old, id: "", name, approved: false });
  },
  DeleteProfile: (id: string): Promise<void> => {
    tcall("DeleteProfile", [id]);
    mockTerminal.profiles = mockTerminal.profiles.filter((pr) => pr.id !== id);
    return Promise.resolve();
  },
  ReorderProfiles: (ids: string[] | null): Promise<void> => {
    tcall("ReorderProfiles", [ids]);
    const order = ids ?? [];
    mockTerminal.profiles = [...mockTerminal.profiles].sort(
      (x, y) => order.indexOf(x.id) - order.indexOf(y.id),
    );
    return Promise.resolve();
  },
  ApproveStartup: (id: string): Promise<void> => {
    tcall("ApproveStartup", [id]);
    mockTerminal.profiles = mockTerminal.profiles.map((pr) =>
      pr.id === id ? { ...pr, approved: true } : pr,
    );
    return Promise.resolve();
  },
  SuggestedProfiles: (projectId: string): Promise<TerminalProfile[]> =>
    Promise.resolve([
      {
        id: "",
        projectId,
        name: "Frontend (web)",
        kind: "frontend",
        shellId: "",
        args: "",
        dirMode: "relative",
        dirValue: "web",
        env: {},
        startup: "",
        approved: false,
        icon: "",
        color: "",
      },
    ]),
  Commands: (projectId: string): Promise<TerminalCommand[]> =>
    Promise.resolve(
      mockTerminal.commands.filter((c) => c.projectId === "" || c.projectId === projectId),
    ),
  SaveCommand: (c: TerminalCommand): Promise<TerminalCommand> => {
    tcall("SaveCommand", [c]);
    if (c.name.trim() === "" || c.command.trim() === "")
      return reject2("INVALID_ARGUMENT", { field: "command" });
    const old = mockTerminal.commands.find((x) => x.id === c.id);
    const saved: TerminalCommand = {
      ...c,
      id: c.id || `command-${String(mockTerminal.commands.length + 1)}`,
      approved: old !== undefined && old.approved && old.command === c.command,
    };
    mockTerminal.commands = old
      ? mockTerminal.commands.map((x) => (x.id === saved.id ? saved : x))
      : [...mockTerminal.commands, saved];
    return Promise.resolve(saved);
  },
  DeleteCommand: (id: string): Promise<void> => {
    tcall("DeleteCommand", [id]);
    mockTerminal.commands = mockTerminal.commands.filter((x) => x.id !== id);
    return Promise.resolve();
  },
  SuggestedCommands: (): Promise<TerminalSuggestion[]> =>
    Promise.resolve([
      { name: "dev", command: "pnpm run dev", dir: "web", source: "package.json" },
      { name: "go test", command: "go test ./...", dir: "", source: "go.mod" },
    ]),
  RunCommand: (req: TerminalRunRequest): Promise<TerminalSession> => {
    tcall("RunCommand", [req]);
    const saved = mockTerminal.commands.find((x) => x.id === req.commandId);
    const command =
      saved ??
      (req.suggestion
        ? { id: "", name: req.suggestion.name, command: req.suggestion.command }
        : undefined);
    if (!command) return reject2("INVALID_ARGUMENT", { field: "command" });
    if (!req.approve && !(saved?.approved ?? false)) return reject2("TERMINAL_CONSENT_REQUIRED");
    if (saved && req.approve && req.remember) saved.approved = true;
    mockTerminal.history.unshift({
      id: `run-${String(mockTerminal.history.length + 1)}`,
      commandId: command.id,
      projectId: req.projectId,
      name: command.name,
      command: command.command,
      ranAt: Date.now(),
      hasExitCode: false,
      exitCode: 0,
    });
    if (req.target === "active") {
      const session = mockTerminal.sessions.find((x) => x.id === req.sessionId);
      return session ? Promise.resolve(session) : reject2("NOT_FOUND");
    }
    return mockOpen({
      shellId: "",
      projectId: req.projectId,
      title: command.name,
      commandId: command.id,
      runsCommand: true,
    });
  },
  History: (projectId: string): Promise<TerminalHistoryEntry[]> =>
    Promise.resolve(
      mockTerminal.history.filter((h) => projectId === "" || h.projectId === projectId),
    ),
  SaveLayout: (layout: string, sessions: TerminalSavedSession[] | null): Promise<void> => {
    mockTerminal.layout = layout;
    mockTerminal.saved = sessions ?? [];
    return Promise.resolve();
  },
  Layout: (): Promise<TerminalLayout> =>
    Promise.resolve({
      layout: mockTerminal.layout,
      sessions: [...mockTerminal.saved],
      restore: mockTerminal.restore,
      restoreContent: mockTerminal.restoreContent,
    }),
  Restore: (saved: TerminalSavedSession): Promise<TerminalSession> => {
    tcall("Restore", [saved.id]);
    return mockOpen({
      shellId: saved.shellId,
      projectId: saved.projectId,
      profileId: saved.profileId,
      title: saved.title,
      dir: saved.dir,
    });
  },
};

/** Backups of the simulated database; reset between tests. */
export const mockBackups: {
  files: BackupFile[];
  restored: string[];
} = { files: [], restored: [] };

export const BackupService = {
  List: (): Promise<BackupFile[]> => Promise.resolve([...mockBackups.files]),
  Create: (): Promise<BackupFile> => {
    const file: BackupFile = {
      name: `nexora-manual-20260101-0000${String(mockBackups.files.length).padStart(2, "0")}.db`,
      kind: BackupKind.BackupManual,
      createdAt: Date.now(),
      size: 1_048_576,
    };
    mockBackups.files.unshift(file);
    return Promise.resolve(file);
  },
  Restore: (name: string): Promise<void> => {
    mockBackups.restored.push(name);
    return Promise.resolve();
  },
  Reveal: resolveVoid,
};

export function Stream(): MockTerminalSocket {
  return new MockTerminalSocket();
}

export const Clipboard = {
  Text: (): Promise<string> => Promise.resolve(mockTerminal.clipboard),
  SetText: (text: string): Promise<void> => {
    mockTerminal.clipboard = text;
    return Promise.resolve();
  },
};

export const Browser = {
  OpenURL: (url: string): Promise<void> => {
    mockTerminal.openedLinks.push(url);
    return Promise.resolve();
  },
};

export function resetMocks(): void {
  Object.assign(mockProjectData, emptyProjectData());
  mockBackups.files = [];
  mockBackups.restored = [];
  Object.assign(mockTerminal, emptyTerminal());
  listeners.clear();
  for (const key of Object.keys(mockSettings)) Reflect.deleteProperty(mockSettings, key);
  Object.assign(mockSettings, DEFAULT_SETTINGS);
  mockJobs.length = 0;
  Object.assign(mockDiscovery, emptyDiscovery());
  mockProjects.length = 0;
  mockGit.info = availableGit();
  Object.assign(mockRepo, emptyRepo());
  Object.assign(mockGitHub, emptyGitHub());
}
