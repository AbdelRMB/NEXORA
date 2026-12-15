import { create } from "zustand";

/**
 * Information shown in the status bar and the topbar indicators. Each module
 * updates its part when it exists (Git: Phase 06, terminals: Phase 05…).
 */
export interface StatusState {
  activeProject: { name: string; branch: string | null } | null;
  terminals: number;
  github: "disconnected" | "connected" | "error";
  /** Discovery scan progress: null when no scan runs. */
  scan: { found: number; progress: number | null } | null;
  backgroundTasks: number;
  unreadNotifications: number;
  overdueTasks: number;
}

export const useStatus = create<StatusState>(() => ({
  activeProject: null,
  terminals: 0,
  github: "disconnected",
  scan: null,
  backgroundTasks: 0,
  unreadNotifications: 0,
  overdueTasks: 0,
}));
