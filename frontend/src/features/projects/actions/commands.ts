import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";

import { terminalController } from "@/features/terminal";
import { ipc, type ProjectSummary } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { toast, useAppErrorHandler } from "@/shared/ui";

import { tabPath, useProjectTabs } from "../view/tab-store";

export type UserStatus = "active" | "archived" | "hidden";

/** Tags of the catalogue. */
export function useTags() {
  return useQuery({ queryKey: queryKeys.projects.tags(), queryFn: ipc.projects.tags });
}

/** Editors installed on the computer. */
export function useEditors() {
  return useQuery({ queryKey: queryKeys.projects.editors(), queryFn: ipc.projects.editors });
}

/** The actions on projects shared by the menus, the grid and the project view. */
export function useProjectCommands() {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const onError = useAppErrorHandler();
  const navigate = useNavigate();
  const refresh = () => queryClient.invalidateQueries({ queryKey: queryKeys.projects.all });
  const ids = (projects: readonly ProjectSummary[]) => projects.map((p) => p.id);

  const favorite = useMutation({
    mutationFn: ({ projects, value }: { projects: ProjectSummary[]; value: boolean }) =>
      ipc.projects.setFavorites(ids(projects), value),
    onError,
    onSettled: refresh,
  });
  const status = useMutation({
    mutationFn: ({ projects, value }: { projects: ProjectSummary[]; value: UserStatus }) =>
      ipc.projects.setStatus(ids(projects), value),
    onError,
    onSuccess: (_, { projects, value }) => {
      toast.success(t(`projects:statusDone.${value}`, { count: projects.length }));
    },
    onSettled: refresh,
  });
  const tag = useMutation({
    mutationFn: ({
      projects,
      tagId,
      add,
    }: {
      projects: ProjectSummary[];
      tagId: string;
      add: boolean;
    }) => ipc.projects.setTag(ids(projects), tagId, add),
    onError,
    onSettled: refresh,
  });
  const exclude = useMutation({
    mutationFn: (project: ProjectSummary) => ipc.discovery.excludePath(project.path),
    onError,
    onSuccess: () => {
      toast.success(t("projects:exclude.done"));
    },
  });
  const relocate = useMutation({
    mutationFn: ({ project, path }: { project: ProjectSummary; path: string }) =>
      ipc.projects.relocate(project.id, path),
    onError,
    onSuccess: () => {
      toast.success(t("projects:locate.done"));
    },
    onSettled: refresh,
  });

  return {
    /** Opens a project on the tab it showed last time. */
    open: (project: ProjectSummary) => {
      const tab = useProjectTabs.getState().tabs[project.id] ?? "overview";
      void navigate({ to: tabPath(tab), params: { projectId: project.id } });
    },
    openIn: (projects: readonly ProjectSummary[], target: "editor" | "explorer") => {
      for (const p of projects) ipc.projects.open(p.id, target).catch(onError);
    },
    terminal: (project: ProjectSummary) => {
      void terminalController.openInProject({ id: project.id, title: project.title });
    },
    favorite: (projects: ProjectSummary[], value: boolean) => {
      favorite.mutate({ projects, value });
    },
    status: (projects: ProjectSummary[], value: UserStatus) => {
      status.mutate({ projects, value });
    },
    tag: (projects: ProjectSummary[], tagId: string, add: boolean) => {
      tag.mutate({ projects, tagId, add });
    },
    exclude: (project: ProjectSummary) => {
      exclude.mutate(project);
    },
    locate: async (project: ProjectSummary) => {
      const path = await ipc.dialogs.chooseFolder(
        t("projects:locate.dialog", { name: project.title }),
      );
      if (path) relocate.mutate({ project, path });
    },
  };
}
