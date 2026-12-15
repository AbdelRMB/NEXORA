import { Activity, GitBranch, Radar, SquareTerminal } from "lucide-react";
import { type ReactNode, useSyncExternalStore } from "react";
import { useTranslation } from "react-i18next";

import { shortcuts } from "@/shared/shortcuts";
import { useStatus } from "@/shared/state/status";
import { cn, Icon, KbdSequence, type LucideIcon } from "@/shared/ui";

function Item({
  icon,
  children,
  faint = false,
}: {
  icon?: LucideIcon;
  children: ReactNode;
  faint?: boolean;
}) {
  return (
    <span
      className={cn("flex h-full items-center gap-1.5 px-2", faint ? "text-faint" : "text-muted")}
    >
      {icon && <Icon icon={icon} size="xs" />}
      {children}
    </span>
  );
}

/** Keys typed so far in an unfinished chord ("Ctrl+K …"). */
function PendingChord() {
  const pending = useSyncExternalStore(
    (listener) => {
      window.addEventListener("keydown", listener);
      return () => {
        window.removeEventListener("keydown", listener);
      };
    },
    () => shortcuts.pendingKeys().join(" "),
  );
  return pending ? <KbdSequence keys={pending} /> : null;
}

export function StatusBar() {
  const { t } = useTranslation();
  const status = useStatus();
  return (
    <footer
      aria-label={t("shell:statusBar.label")}
      className="border-border bg-bg-subtle flex h-6 shrink-0 items-center border-t text-2xs"
    >
      <Item icon={GitBranch} faint={!status.activeProject}>
        {status.activeProject
          ? `${status.activeProject.name} · ${status.activeProject.branch ?? t("shell:statusBar.detached")}`
          : t("shell:statusBar.noProject")}
      </Item>
      <Item icon={SquareTerminal}>
        {t("shell:statusBar.terminals", { count: status.terminals })}
      </Item>
      <Item icon={Radar} faint={!status.scan}>
        {status.scan
          ? t("shell:statusBar.scanRunning", {
              found: status.scan.found,
              progress: Math.round(status.scan.progress ?? 0),
            })
          : t("shell:statusBar.scanIdle")}
      </Item>
      {status.backgroundTasks > 0 && (
        <Item icon={Activity}>{t("shell:statusBar.tasks", { count: status.backgroundTasks })}</Item>
      )}
      <div className="flex-1" />
      <span className="px-2">
        <PendingChord />
      </span>
      {/* Reserved for extensions (Phase 17). */}
      <div data-slot="statusbar-extensions" className="flex h-full items-center" />
    </footer>
  );
}
