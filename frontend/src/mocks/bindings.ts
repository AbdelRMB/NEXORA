// Stand-in for src/shared/lib/bindings.ts, used by tests and by the
// browser-only development mode (pnpm dev:web), where no Go backend runs.
import type {
  AppInfo,
  DiscoveryRoot,
  DiscoveryRun,
  DiscoveryStatus,
  DiscoveryVolume,
  ExclusionTest,
  GitInfo,
  GitStatus,
  Job,
  Project,
  ProjectFilter,
  ProjectPage,
  ProjectSummary,
} from "@/bindings/github.com/AbdelRMB/NEXORA/internal/app/dto";
import type { Rule } from "@/bindings/github.com/AbdelRMB/NEXORA/internal/discovery";

export type {
  AppInfo,
  AppPaths,
  DiscoveryRoot,
  DiscoveryRun,
  DiscoveryStatus,
  DiscoveryVolume,
  ExclusionTest,
  GitInfo,
  GitStatus,
  Job,
  Project,
  ProjectFilter,
  ProjectPage,
  ProjectSummary,
  SettingDefinition,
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
  Rule as ExclusionRule,
  ProjectsDiscovered,
  ProjectsMissing,
  RootCompleted,
} from "@/bindings/github.com/AbdelRMB/NEXORA/internal/discovery";
export type { StatusChanged as GitStatusChanged } from "@/bindings/github.com/AbdelRMB/NEXORA/internal/git";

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
  "git.path": "",
  // The first-run assistant is shown only by the tests that ask for it.
};

/** Settings kept in memory; reset between tests by resetMocks. */
export const mockSettings: Record<string, unknown> = { ...DEFAULT_SETTINGS };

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
  exclusions: Rule[];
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
    exclusions: [],
    pickedFolder: "",
  };
}

const removeById = (list: { id: string }[], id: string) => {
  const index = list.findIndex((item) => item.id === id);
  if (index >= 0) list.splice(index, 1);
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
  ExcludePath: resolveVoid,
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
    if (!summary) {
      const cause = { code: "NOT_FOUND", params: {}, retryable: false };
      return Promise.reject(new Error("NOT_FOUND", { cause }));
    }
    return Promise.resolve({
      summary,
      displayName: "",
      description: "",
      primaryLanguage: "",
      volumeId: "",
    });
  },
  SetFavorite: (id: string, favorite: boolean): Promise<void> => {
    const project = mockProjects.find((p) => p.id === id);
    if (project) project.favorite = favorite;
    return Promise.resolve();
  },
};

/** State of the simulated Git module; reset between tests. */
export const mockGit: { info: GitInfo } = { info: availableGit() };

function availableGit(): GitInfo {
  return { available: true, version: "2.52.0", minimum: "2.30.0", errorCode: "" };
}

export const GitService = {
  Info: (): Promise<GitInfo> => Promise.resolve({ ...mockGit.info }),
  Status: (): Promise<GitStatus> =>
    Promise.resolve({
      head: { branch: "main", commit: "", detached: false, unborn: false },
      upstream: "",
      hasAheadBehind: false,
      ahead: 0,
      behind: 0,
      staged: 0,
      unstaged: 0,
      untracked: 0,
      conflicts: 0,
      entries: [],
      truncated: false,
    }),
  Refresh: (): Promise<string> => Promise.resolve("job-git"),
};

/** Native dialogs: the folder picker returns mockDiscovery.pickedFolder. */
export const Dialogs = {
  OpenFile: (): Promise<string> => Promise.resolve(mockDiscovery.pickedFolder),
};

export function resetMocks(): void {
  listeners.clear();
  for (const key of Object.keys(mockSettings)) Reflect.deleteProperty(mockSettings, key);
  Object.assign(mockSettings, DEFAULT_SETTINGS);
  mockJobs.length = 0;
  Object.assign(mockDiscovery, emptyDiscovery());
  mockProjects.length = 0;
  mockGit.info = availableGit();
}
