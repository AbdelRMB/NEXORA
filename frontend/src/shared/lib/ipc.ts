// Single entry point to the Go backend. Features call `ipc`, never the
// generated bindings, so that errors are normalised and calls can be mocked.
import {
  type AppInfo,
  AppService,
  Dialogs,
  type DiscoveredProject as RawDiscoveredProject,
  type DiscoveryProgress as RawDiscoveryProgress,
  type DiscoveryRoot,
  type DiscoveryRun,
  DiscoveryService,
  type DiscoveryStatus as RawDiscoveryStatus,
  type DiscoveryVolume,
  type ExclusionRule as RawExclusionRule,
  type ExclusionTest as RawExclusionTest,
  type Job,
  JobsService,
  SettingsService,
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
export type DiscoveredProject = Plain<RawDiscoveredProject>;
export type ExclusionRule = Plain<RawExclusionRule>;
export type ExclusionTest = Plain<RawExclusionTest>;
export type { AppInfo, DiscoveryRoot, DiscoveryRun, DiscoveryVolume, Job };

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
    pause: (): Promise<void> => call("DiscoveryService.Pause", () => DiscoveryService.Pause()),
    resume: (): Promise<void> => call("DiscoveryService.Resume", () => DiscoveryService.Resume()),
    cancel: (): Promise<void> => call("DiscoveryService.Cancel", () => DiscoveryService.Cancel()),
    runs: async (): Promise<DiscoveryRun[]> =>
      (await call("DiscoveryService.Runs", () => DiscoveryService.Runs())) ?? [],
    projects: async (): Promise<DiscoveredProject[]> =>
      (await call("DiscoveryService.Projects", () => DiscoveryService.Projects())) ?? [],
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
    exclusions: async (): Promise<ExclusionRule[]> =>
      (await call("DiscoveryService.Exclusions", () => DiscoveryService.Exclusions())) ?? [],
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
