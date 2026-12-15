// Stand-in for src/shared/lib/bindings.ts, used by tests and by the
// browser-only development mode (pnpm dev:web), where no Go backend runs.
import type { AppInfo } from "@/bindings/github.com/AbdelRMB/NEXORA/internal/app/dto";

export type { AppInfo, AppPaths } from "@/bindings/github.com/AbdelRMB/NEXORA/internal/app/dto";

export const mockAppInfo: AppInfo = {
  version: "0.0.0-web",
  commit: "mock",
  os: "web",
  arch: "mock",
  goVersion: "none",
  paths: { data: "/mock/data", logs: "/mock/logs", cache: "/mock/cache" },
};

export const AppService = {
  Info: (): Promise<AppInfo> => Promise.resolve(mockAppInfo),
};
