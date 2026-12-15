import { Link } from "@tanstack/react-router";
import { FolderGit2 } from "lucide-react";
import { useTranslation } from "react-i18next";

import { cn, Icon } from "@/shared/ui";

import { useDiscoveryStatus } from "./hooks";

/** Status bar entry: GitHub search in progress, or idle. Opens Projects. */
export function DiscoveryStatusItem() {
  const { t } = useTranslation();
  const { data: status } = useDiscoveryStatus();
  const running = status?.running ?? false;
  const totals = status?.progress?.totals;
  return (
    <Link
      to="/projects"
      title={t("projects:statusBar.open")}
      className={cn(
        "hover:bg-surface-hover flex h-full items-center gap-1.5 px-2",
        running ? "text-muted" : "text-faint",
      )}
    >
      <Icon icon={FolderGit2} size="xs" className={running ? "text-accent" : ""} />
      {running
        ? t("projects:statusBar.running", {
            found: totals?.github ?? 0,
            folders: totals?.visited ?? 0,
          })
        : t("projects:statusBar.idle")}
    </Link>
  );
}
