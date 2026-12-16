import { Link } from "@tanstack/react-router";
import { EyeOff, SlidersHorizontal } from "lucide-react";
import { useTranslation } from "react-i18next";

import { useShellDialog, useSidebar, useVisibleNavItems } from "@/app/layout/layout-store";
import type { NavItem } from "@/app/layout/nav";
import { FavoriteProjects } from "@/features/projects";
import { useShortcutKeys } from "@/shared/shortcuts";
import { useStatus } from "@/shared/state/status";
import { Badge, cn, ContextMenu, Icon, type MenuEntry, Tooltip } from "@/shared/ui";

function SidebarLink({ item, collapsed }: { item: NavItem; collapsed: boolean }) {
  const { t } = useTranslation();
  const count = useStatus((state) => (item.badge ? state[item.badge] : 0));
  const shortcut = useShortcutKeys(`nav.${item.id}`);
  const setHidden = useSidebar((state) => state.setHidden);
  const openDialog = useShellDialog((state) => state.setOpen);
  const label = t(item.labelKey);

  const menu: MenuEntry[] = [
    {
      kind: "item",
      id: "hide",
      label: t("shell:sidebar.hide", { item: label }),
      icon: EyeOff,
      disabled: item.locked === true,
      onSelect: () => {
        setHidden(item.id, true);
      },
    },
    { kind: "separator", id: "sep" },
    {
      kind: "item",
      id: "customize",
      label: t("shell:sidebar.customize"),
      icon: SlidersHorizontal,
      onSelect: () => {
        openDialog("customizeSidebar");
      },
    },
  ];

  const link = (
    <Link
      to={item.to}
      aria-label={collapsed ? label : undefined}
      className={cn(
        "text-muted hover:bg-surface-hover hover:text-fg relative flex h-7 items-center gap-2.5 rounded-md text-sm",
        collapsed ? "justify-center" : "px-2",
      )}
      activeProps={{ className: "bg-surface text-fg font-medium", "aria-current": "page" }}
    >
      <Icon icon={item.icon} size="md" />
      {!collapsed && <span className="flex-1 truncate">{label}</span>}
      {count > 0 &&
        (collapsed ? (
          <span className="bg-accent absolute top-1 right-1.5 size-1.5 rounded-full" />
        ) : (
          <Badge tone="accent">{count}</Badge>
        ))}
    </Link>
  );

  return (
    <li>
      <ContextMenu items={menu}>
        {collapsed ? (
          <Tooltip content={label} shortcut={shortcut} side="right">
            {link}
          </Tooltip>
        ) : (
          link
        )}
      </ContextMenu>
    </li>
  );
}

export function Sidebar({ collapsed }: { collapsed: boolean }) {
  const { t } = useTranslation();
  const items = useVisibleNavItems();
  const settings = items.filter((item) => item.id === "settings");
  const main = items.filter((item) => item.id !== "settings");
  return (
    <nav
      aria-label={t("shell:sidebar.label")}
      className="bg-bg-subtle flex h-full flex-col overflow-hidden py-2"
    >
      <div className={cn("flex-1 overflow-y-auto", collapsed ? "px-1.5" : "px-2")}>
        <ul className="flex flex-col gap-0.5">
          {main.map((item) => (
            <SidebarLink key={item.id} item={item} collapsed={collapsed} />
          ))}
        </ul>
        <FavoriteProjects collapsed={collapsed} />
      </div>
      <ul className={cn("flex flex-col gap-0.5", collapsed ? "px-1.5" : "px-2")}>
        {settings.map((item) => (
          <SidebarLink key={item.id} item={item} collapsed={collapsed} />
        ))}
      </ul>
    </nav>
  );
}
