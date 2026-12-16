import { Link, Outlet } from "@tanstack/react-router";
import {
  FolderGit2,
  GitPullRequest,
  Paintbrush,
  Settings,
  SlidersHorizontal,
  SquareTerminal,
} from "lucide-react";
import { useTranslation } from "react-i18next";

import { Icon, ViewHeader } from "@/shared/ui";

const SECTIONS = [
  { to: "/settings/general", labelKey: "settings:sections.general", icon: SlidersHorizontal },
  { to: "/settings/appearance", labelKey: "settings:sections.appearance", icon: Paintbrush },
  { to: "/settings/projects", labelKey: "settings:sections.projects", icon: FolderGit2 },
  { to: "/settings/terminal", labelKey: "settings:sections.terminal", icon: SquareTerminal },
  { to: "/settings/github", labelKey: "settings:sections.github", icon: GitPullRequest },
] as const;

export function SettingsLayout() {
  const { t } = useTranslation();
  return (
    <div className="flex h-full flex-col">
      <ViewHeader icon={Settings} title={t("shell:nav.settings")} />
      <div className="flex min-h-0 flex-1">
        <nav
          aria-label={t("settings:sections.label")}
          className="border-border flex w-48 shrink-0 flex-col gap-0.5 border-r p-2"
        >
          {SECTIONS.map((section) => (
            <Link
              key={section.to}
              to={section.to}
              className="text-muted hover:bg-surface-hover hover:text-fg flex h-7 items-center gap-2 rounded-md px-2 text-sm"
              activeProps={{ className: "bg-surface text-fg", "aria-current": "page" }}
            >
              <Icon icon={section.icon} size="sm" />
              {t(section.labelKey)}
            </Link>
          ))}
        </nav>
        <div className="min-w-0 flex-1 overflow-auto">
          <div className="max-w-2xl p-6">
            <Outlet />
          </div>
        </div>
      </div>
    </div>
  );
}

export function SettingsSection({
  title,
  description,
  children,
}: {
  title: string;
  description?: string;
  children: React.ReactNode;
}) {
  return (
    <section className="border-border mb-6 border-b pb-6 last:border-b-0">
      <h2 className="text-sm font-semibold">{title}</h2>
      {description && <p className="text-faint mt-0.5 text-xs">{description}</p>}
      <div className="mt-3 flex flex-col gap-3">{children}</div>
    </section>
  );
}
