import { create } from "zustand";

import type { ProjectSummary } from "@/shared/lib/ipc";

/** Dialogs opened by the project menus, rendered once by ProjectDialogs. */
export const useProjectDialogs = create<{
  remove: ProjectSummary[] | null;
  newTag: ProjectSummary[] | null;
  deleteFromDisk: ProjectSummary | null;
  open: (dialog: "remove" | "newTag", projects: ProjectSummary[]) => void;
  openDelete: (project: ProjectSummary) => void;
  close: () => void;
}>((set) => ({
  remove: null,
  newTag: null,
  deleteFromDisk: null,
  open: (dialog, projects) => {
    set({ [dialog]: projects });
  },
  openDelete: (project) => {
    set({ deleteFromDisk: project });
  },
  close: () => {
    set({ remove: null, newTag: null, deleteFromDisk: null });
  },
}));
