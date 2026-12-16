import { useQuery } from "@tanstack/react-query";
import { AlertTriangle } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { useGitDetails } from "@/features/git";
import { ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { MultiSelect } from "@/shared/ui";

import { useGitHubMutation, useGitHubProject, useGitHubStatus } from "../hooks";

/** The Git trailer GitHub reads to credit the co-authors of a commit. */
const CO_AUTHOR_TRAILER = "Co-authored-by";

/** Builds the trailer lines of the chosen co-authors. */
export function coAuthorLines(people: readonly { login: string; email: string }[]): string[] {
  return people.map((p) => `${CO_AUTHOR_TRAILER}: ${p.login} <${p.email}>`);
}

/**
 * GitHub additions to the commit form: co-authors chosen among the
 * collaborators, and a warning when the commits would not be credited to
 * the connected account.
 */
export function GitHubCommitExtras({
  projectId,
  identityEmail,
  onTrailers,
}: {
  projectId: string;
  identityEmail: string;
  onTrailers: (lines: string[]) => void;
}) {
  const { t } = useTranslation();
  const status = useGitHubStatus();
  const repo = useGitHubProject(projectId);
  const details = useGitDetails(projectId);
  const connected = status.data?.account?.status === "connected";
  const linked = repo.isSuccess && repo.data.level === 3;
  const [chosen, setChosen] = useState<string[]>([]);
  const collaborators = useQuery({
    queryKey: queryKeys.github.collaborators(projectId),
    queryFn: () => ipc.github.collaborators(projectId),
    enabled: connected && linked,
    retry: false,
  });
  const attribution = useQuery({
    queryKey: [...queryKeys.github.attribution(projectId), identityEmail],
    queryFn: () => ipc.github.attribution(projectId),
    enabled: connected && linked && identityEmail !== "",
  });
  const useNoReply = useGitHubMutation((email: string) =>
    ipc.git.setIdentity(projectId, details.data?.identityName ?? "", email, false),
  );
  const people = useMemo(() => collaborators.data ?? [], [collaborators.data]);
  useEffect(() => {
    onTrailers(coAuthorLines(people.filter((p) => chosen.includes(p.login))));
  }, [chosen, people, onTrailers]);
  if (!connected || !linked) return null;
  const a = attribution.data;
  return (
    <>
      {people.length > 0 && (
        <MultiSelect
          label={t("github:commit.coAuthors")}
          placeholder={t("github:commit.coAuthors")}
          values={chosen}
          onValuesChange={setChosen}
          options={people.map((p) => ({ value: p.login, label: p.login }))}
        />
      )}
      {a && !a.matches && (
        <p className="text-warning flex items-start gap-1.5 text-xs">
          <AlertTriangle aria-hidden className="mt-0.5 size-3.5 shrink-0" />
          <span>
            {t("github:commit.notAttributed", { email: a.identityEmail })}{" "}
            <button
              type="button"
              className="text-accent hover:underline"
              onClick={() => {
                useNoReply.mutate(a.noReply);
              }}
            >
              {t("github:commit.useNoReply", { email: a.noReply })}
            </button>
          </span>
        </p>
      )}
    </>
  );
}
