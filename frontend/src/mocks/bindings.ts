// Stand-in for src/shared/lib/bindings.ts, used by tests and by the
// browser-only development mode (pnpm dev:web), where no Go backend runs.
import type {
  AppInfo,
  DiscoveredProject,
  DiscoveryRoot,
  DiscoveryRun,
  DiscoveryStatus,
  DiscoveryVolume,
  ExclusionTest,
  Job,
} from "@/bindings/github.com/AbdelRMB/NEXORA/internal/app/dto";
import type { Rule } from "@/bindings/github.com/AbdelRMB/NEXORA/internal/discovery";

export type {
  AppInfo,
  AppPaths,
  DiscoveredProject,
  DiscoveryRoot,
  DiscoveryRun,
  DiscoveryStatus,
  DiscoveryVolume,
  ExclusionTest,
  Job,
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
  projects: DiscoveredProject[];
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
    projects: [],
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
  Projects: () => Promise.resolve([...mockDiscovery.projects]),
  AddProject: (path: string): Promise<string> => {
    const id = `manual-${String(mockDiscovery.projects.length + 1)}`;
    const name = path.split(/[\\/]/).pop() ?? path;
    mockDiscovery.projects.push({
      id,
      name,
      path,
      source: "manual",
      status: "active",
      kind: "project",
      branch: "",
      provider: "",
      owner: "",
      repo: "",
      github: false,
      clones: 0,
      technologies: [],
      lastActivityAt: 0,
      foundAt: Date.now(),
    });
    return Promise.resolve(id);
  },
  DeleteFromDisk: (id: string): Promise<void> => {
    removeById(mockDiscovery.projects, id);
    return Promise.resolve();
  },
  IgnoreProject: (id: string): Promise<void> => {
    removeById(mockDiscovery.projects, id);
    return Promise.resolve();
  },
  ExcludePath: resolveVoid,
  TestExclusion: (): Promise<ExclusionTest> => Promise.resolve({ excluded: false, rule: null }),
  Exclusions: () => Promise.resolve([...mockDiscovery.exclusions]),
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
}
