// Single entry point to the Go backend. Features call `ipc`, never the
// generated bindings, so that errors are normalised and calls can be mocked.
import { type AppInfo, AppService } from "@/shared/lib/bindings";
import { toAppError } from "@/shared/lib/errors";

export type { AppInfo };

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

export const ipc = {
  app: {
    info: (): Promise<AppInfo> => call("AppService.Info", () => AppService.Info()),
  },
};
