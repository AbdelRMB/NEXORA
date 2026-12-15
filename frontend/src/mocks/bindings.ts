// Stand-in for src/shared/lib/bindings.ts, used by tests and by the
// browser-only development mode (pnpm dev:web), where no Go backend runs.
import type { AppInfo, Job } from "@/bindings/github.com/AbdelRMB/NEXORA/internal/app/dto";

export type {
  AppInfo,
  AppPaths,
  Job,
  SettingDefinition,
} from "@/bindings/github.com/AbdelRMB/NEXORA/internal/app/dto";
export type {
  JobFinished,
  JobProgress,
  SettingsChanged,
} from "@/bindings/github.com/AbdelRMB/NEXORA/internal/core";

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

export function resetMocks(): void {
  listeners.clear();
  for (const key of Object.keys(mockSettings)) Reflect.deleteProperty(mockSettings, key);
  Object.assign(mockSettings, DEFAULT_SETTINGS);
  mockJobs.length = 0;
}
