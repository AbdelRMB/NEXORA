import { useTranslation } from "react-i18next";

import type { GitHubRepo } from "@/shared/lib/ipc";
import { Badge, RelativeTime } from "@/shared/ui";

const TONES: Record<string, "success" | "info" | "warning" | "danger" | "neutral"> = {
  SYNCED: "success",
  AHEAD: "info",
  BEHIND: "warning",
  DIVERGED: "danger",
  REMOTE_CHANGED_SINCE_FETCH: "warning",
  NO_UPSTREAM: "neutral",
  DETACHED: "neutral",
  UNKNOWN: "neutral",
};

/** The sync state, with where it comes from and when. */
export function SyncBadge({
  repo,
  withSource = false,
}: {
  repo: GitHubRepo;
  withSource?: boolean;
}) {
  const { t } = useTranslation();
  return (
    <span className="flex min-w-0 flex-col">
      <span className="flex items-center gap-1.5">
        <Badge tone={TONES[repo.sync] ?? "neutral"}>
          {t(`github:sync.${repo.sync}`, { count: repo.remoteBehind })}
        </Badge>
        {repo.changes > 0 && (
          <Badge tone="warning">{t("github:sync.changes", { count: repo.changes })}</Badge>
        )}
      </span>
      {withSource && (
        <span className="text-faint text-xs">
          {repo.syncSource === "github" ? (
            <>
              {t("github:sync.verified")} <RelativeTime date={repo.verifiedAt} />
            </>
          ) : repo.fetchedAt > 0 ? (
            <>
              {t("github:sync.fromFetch")} <RelativeTime date={repo.fetchedAt} />
            </>
          ) : (
            t("github:sync.neverFetched")
          )}
        </span>
      )}
    </span>
  );
}

/** Why a repository cannot be reached, or its level. */
export function AccessBadge({ repo }: { repo: GitHubRepo }) {
  const { t } = useTranslation();
  if (repo.level === 3) return <Badge tone="success">{t("github:access.accessible")}</Badge>;
  if (repo.level === 2) return <Badge>{t("github:access.unverified")}</Badge>;
  return (
    <Badge tone="danger">
      {t(`github:access.${repo.access}`, { defaultValue: t("github:access.unavailable") })}
    </Badge>
  );
}
