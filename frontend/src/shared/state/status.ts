import { create } from "zustand";

/**
 * Information shown in the status bar and the topbar indicators. Each module
 * updates its part when it exists (Git: Phase 06, terminals: Phase 05…).
 */
export interface StatusState {
  activeProject: { name: string; branch: string | null } | null;
  terminals: number;
  github: "disconnected" | "connected" | "error";
  unreadNotifications: number;
  overdueTasks: number;
}

export const useStatus = create<StatusState>(() => ({
  activeProject: null,
  terminals: 0,
  github: "disconnected",
  unreadNotifications: 0,
  overdueTasks: 0,
}));
