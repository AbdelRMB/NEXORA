import { useNavigate } from "@tanstack/react-router";
import { CloudOff, GitPullRequest } from "lucide-react";
import { useTranslation } from "react-i18next";

import { cn, Icon, Tooltip } from "@/shared/ui";

import { useGitHubStatus } from "../hooks";

/** Status bar item: account, offline state and API quota. */
export function GitHubStatusItem() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const status = useGitHubStatus();
  const s = status.data;
  if (!s?.account) return null;
  const low = s.rate.limit > 0 && s.rate.remaining < s.rate.limit * 0.1;
  const label = !s.online
    ? t("github:status.offline")
    : s.account.status === "expired"
      ? t("github:status.expired")
      : t("github:status.quota", { remaining: s.rate.remaining, limit: s.rate.limit });
  return (
    <Tooltip content={label}>
      <button
        type="button"
        onClick={() => {
          void navigate({ to: "/settings/github" });
        }}
        className={cn(
          "hover:bg-surface-hover flex h-full items-center gap-1.5 px-2",
          !s.online || s.account.status === "expired" || low ? "text-warning" : "text-muted",
        )}
      >
        <Icon icon={s.online ? GitPullRequest : CloudOff} size="xs" />
        <span>@{s.account.login}</span>
      </button>
    </Tooltip>
  );
}
