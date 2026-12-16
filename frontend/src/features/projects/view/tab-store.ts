import { create } from "zustand";
import { persist } from "zustand/middleware";

export const PROJECT_TABS = [
  "overview",
  "files",
  "git",
  "github",
  "terminals",
  "tasks",
  "notes",
  "settings",
] as const;
export type ProjectTab = (typeof PROJECT_TABS)[number];

/** The last tab shown for each project, reopened next time. */
export const useProjectTabs = create<{
  tabs: Record<string, ProjectTab>;
  remember: (projectId: string, tab: ProjectTab) => void;
}>()(
  persist(
    (set) => ({
      tabs: {},
      remember: (projectId, tab) => {
        set((s) => (s.tabs[projectId] === tab ? s : { tabs: { ...s.tabs, [projectId]: tab } }));
      },
    }),
    { name: "nexora.projects.tabs", version: 1 },
  ),
);

/** Route of a project tab. */
export function tabPath(tab: ProjectTab): string {
  return tab === "overview" ? "/projects/$projectId" : `/projects/$projectId/${tab}`;
}

/** Forgets the tabs (tests). */
export function resetProjectTabs(): void {
  useProjectTabs.setState({ tabs: {} });
}
