import { FolderPlus, GitPullRequest, Plus } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { create } from "zustand";
import { persist } from "zustand/middleware";

import { Button, Tabs, TabsContent, ViewHeader } from "@/shared/ui";

import { CloneDialog } from "../dialogs/CloneDialog";
import { CreateRepositoryDialog } from "../dialogs/RepositoryDialogs";
import { useGitHubRepositories } from "../hooks";
import { CurrentRepository } from "./CurrentRepository";
import { RepositoriesTable } from "./RepositoriesTable";

/** The tab and the repository shown, kept between sessions. */
export const useGitHubPage = create<{
  tab: "repositories" | "current";
  projectId: string | null;
  setTab: (tab: "repositories" | "current") => void;
  open: (projectId: string) => void;
}>()(
  persist(
    (set) => ({
      tab: "repositories",
      projectId: null,
      setTab: (tab) => {
        set({ tab });
      },
      open: (projectId) => {
        set({ projectId, tab: "current" });
      },
    }),
    { name: "nexora.github.page" },
  ),
);

/** The GitHub section: every repository, and the GitHub Desktop view. */
export function GitHubPage() {
  const { t } = useTranslation();
  const tab = useGitHubPage((s) => s.tab);
  const setTab = useGitHubPage((s) => s.setTab);
  const projectId = useGitHubPage((s) => s.projectId);
  const open = useGitHubPage((s) => s.open);
  const repos = useGitHubRepositories();
  const [dialog, setDialog] = useState<"clone" | "create" | null>(null);
  return (
    <div className="flex h-full min-h-0 flex-col">
      <ViewHeader
        icon={GitPullRequest}
        title={t("shell:nav.github")}
        description={t("github:page.description")}
        actions={
          <div className="flex items-center gap-2">
            <Button
              size="sm"
              variant="secondary"
              icon={FolderPlus}
              onClick={() => {
                setDialog("clone");
              }}
            >
              {t("github:page.clone")}
            </Button>
            <Button
              size="sm"
              variant="secondary"
              icon={Plus}
              onClick={() => {
                setDialog("create");
              }}
            >
              {t("github:page.create")}
            </Button>
          </div>
        }
      />
      <Tabs
        label={t("github:page.sections")}
        value={tab}
        onValueChange={setTab}
        items={[
          { value: "repositories", label: t("github:page.repositories") },
          { value: "current", label: t("github:page.current") },
        ]}
        className="min-h-0 flex-1"
      >
        <TabsContent value="repositories" className="min-h-0 flex-1">
          <RepositoriesTable onOpenRepository={open} />
        </TabsContent>
        <TabsContent value="current" className="min-h-0 flex-1">
          <CurrentRepository
            repos={(repos.data?.items ?? []).filter(
              (r) => r.projectStatus !== "missing" && r.projectStatus !== "volume_unavailable",
            )}
            projectId={projectId}
            onProjectChange={open}
          />
        </TabsContent>
      </Tabs>
      {dialog === "clone" && (
        <CloneDialog
          open
          onOpenChange={() => {
            setDialog(null);
          }}
        />
      )}
      {dialog === "create" && (
        <CreateRepositoryDialog
          open
          onOpenChange={() => {
            setDialog(null);
          }}
        />
      )}
    </div>
  );
}
