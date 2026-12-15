// Single entry point to the generated Wails bindings. Features never import
// frontend/bindings directly, so the IPC contract can be mocked and evolved
// in one place.
import { AppService } from "@/bindings/github.com/AbdelRMB/NEXORA/internal/app";
import type { AppInfo } from "@/bindings/github.com/AbdelRMB/NEXORA/internal/app/dto";

export type { AppInfo };

export const ipc = {
  app: {
    info: (): Promise<AppInfo> => AppService.Info(),
  },
};
