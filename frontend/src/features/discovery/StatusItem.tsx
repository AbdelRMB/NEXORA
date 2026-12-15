import { Link } from "@tanstack/react-router";
import { Radar } from "lucide-react";
import { useTranslation } from "react-i18next";

import { cn, Icon } from "@/shared/ui";

import { useDiscoveryStatus, useScanPaused } from "./hooks";

/** Status bar entry: scan progress, or idle. Opens the discovery view. */
export function DiscoveryStatusItem() {
  const { t } = useTranslation();
  const { data: status } = useDiscoveryStatus();
  const paused = useScanPaused(status);
  const running = status?.running ?? false;
  const progress = status?.progress;
  const current = progress?.roots?.find((root) => root.state === "running");
  let label = t("discovery:status.idle");
  if (running) {
    label = paused
      ? t("discovery:status.paused")
      : t("discovery:status.running", {
          folders: progress?.totals.visited ?? 0,
          found: (progress?.totals.repos ?? 0) + (progress?.totals.projects ?? 0),
        });
  }
  return (
    <Link
      to="/projects/discovery"
      title={
        current
          ? t("discovery:status.openViewAt", { path: current.path })
          : t("discovery:status.openView")
      }
      className={cn(
        "hover:bg-surface-hover flex h-full items-center gap-1.5 px-2",
        running ? "text-muted" : "text-faint",
      )}
    >
      <Icon icon={Radar} size="xs" className={running && !paused ? "text-accent" : ""} />
      {label}
    </Link>
  );
}
