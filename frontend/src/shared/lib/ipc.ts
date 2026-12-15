// Single entry point to the Go backend. Features call `ipc`, never the
// generated bindings, so that errors are normalised and calls can be mocked.
import {
  type AppInfo,
  AppService,
  type Job,
  JobsService,
  SettingsService,
} from "@/shared/lib/bindings";
import { toAppError } from "@/shared/lib/errors";

export type { AppInfo, Job };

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
  jobs: {
    list: async (): Promise<Job[]> =>
      (await call("JobsService.List", () => JobsService.List())) ?? [],
    cancel: (id: string): Promise<void> => call("JobsService.Cancel", () => JobsService.Cancel(id)),
    pause: (id: string): Promise<void> => call("JobsService.Pause", () => JobsService.Pause(id)),
    resume: (id: string): Promise<void> => call("JobsService.Resume", () => JobsService.Resume(id)),
  },
};
