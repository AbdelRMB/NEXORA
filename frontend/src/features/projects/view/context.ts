import { createContext, useContext } from "react";

import type { Project } from "@/shared/lib/ipc";

/** The project of the view, shared by all its tabs. */
export const ProjectContext = createContext<Project | null>(null);

/** The project of the current view; only inside a project view. */
export function useCurrentProject(): Project {
  const project = useContext(ProjectContext);
  if (!project) throw new Error("useCurrentProject outside a project view");
  return project;
}
