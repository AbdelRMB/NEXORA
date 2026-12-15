import { Link, useMatches } from "@tanstack/react-router";
import {
  Bell,
  Check,
  ChevronDown,
  ChevronRight,
  Layers,
  PanelBottom,
  PanelLeft,
  PanelRight,
  Search,
} from "lucide-react";
import { Fragment } from "react";
import { useTranslation } from "react-i18next";

import { togglePanel, usePanelState } from "@/app/layout/panels";
import { usePalette } from "@/features/search";
import { useShortcutKeys } from "@/shared/shortcuts";
import { useStatus } from "@/shared/state/status";
import {
  Badge,
  Button,
  cn,
  DropdownMenu,
  Icon,
  IconButton,
  KbdSequence,
  StatusDot,
  Tooltip,
} from "@/shared/ui";

/** Provisional until workspaces exist (Phase 15): a single default workspace. */
function WorkspaceSwitcher() {
  const { t } = useTranslation();
  return (
    <DropdownMenu
      trigger={
        <Button variant="ghost" size="sm" className="gap-1.5 px-2">
          <Icon icon={Layers} size="sm" className="text-accent-text" />
          {t("shell:workspace.default")}
          <Icon icon={ChevronDown} size="xs" className="text-faint" />
        </Button>
      }
      items={[
        { kind: "label", id: "title", label: t("shell:workspace.title") },
        {
          kind: "item",
          id: "default",
          label: t("shell:workspace.default"),
          icon: Check,
          onSelect: () => undefined,
        },
      ]}
    />
  );
}

function Breadcrumb() {
  const { t } = useTranslation();
  const crumbs = useMatches().filter((match) => match.staticData.titleKey);
  return (
    <ol aria-label={t("shell:breadcrumb")} className="flex min-w-0 items-center gap-1 text-sm">
      {crumbs.map((match, i) => {
        const last = i === crumbs.length - 1;
        return (
          <Fragment key={match.id}>
            {i > 0 && <Icon icon={ChevronRight} size="xs" className="text-faint" />}
            <li className="truncate">
              {last ? (
                <span aria-current="page" className="text-fg font-medium">
                  {t(match.staticData.titleKey ?? "")}
                </span>
              ) : (
                <Link to={match.pathname} className="text-muted hover:text-fg">
                  {t(match.staticData.titleKey ?? "")}
                </Link>
              )}
            </li>
          </Fragment>
        );
      })}
    </ol>
  );
}

function PanelToggles() {
  const { t } = useTranslation();
  const collapsed = usePanelState();
  const keys = {
    sidebar: useShortcutKeys("layout.toggleSidebar"),
    bottom: useShortcutKeys("layout.toggleBottomPanel"),
    right: useShortcutKeys("layout.toggleRightPanel"),
  };
  const toggles = [
    { id: "sidebar", icon: PanelLeft, label: t("shell:panels.toggleSidebar") },
    { id: "bottom", icon: PanelBottom, label: t("shell:panels.toggleBottom") },
    { id: "right", icon: PanelRight, label: t("shell:panels.toggleRight") },
  ] as const;
  return (
    <div className="flex items-center">
      {toggles.map((toggle) => (
        <IconButton
          key={toggle.id}
          icon={toggle.icon}
          label={toggle.label}
          shortcut={keys[toggle.id]}
          aria-pressed={!collapsed[toggle.id]}
          className={cn(!collapsed[toggle.id] && "text-fg")}
          onClick={() => {
            togglePanel(toggle.id);
          }}
        />
      ))}
    </div>
  );
}

export function Topbar() {
  const { t } = useTranslation();
  const openPalette = usePalette((state) => state.setOpen);
  const paletteKeys = useShortcutKeys("palette.open");
  const github = useStatus((state) => state.github);
  const unread = useStatus((state) => state.unreadNotifications);
  return (
    <header className="border-border bg-bg-subtle grid h-10 shrink-0 grid-cols-[1fr_minmax(240px,420px)_1fr] items-center gap-3 border-b px-2">
      <div className="flex min-w-0 items-center gap-2">
        <WorkspaceSwitcher />
        <span className="bg-border h-4 w-px" />
        <Breadcrumb />
      </div>
      <button
        type="button"
        onClick={() => {
          openPalette(true);
        }}
        className="border-border bg-bg text-faint hover:border-border-strong hover:text-muted flex h-7 items-center gap-2 rounded-md border px-2 text-sm"
      >
        <Icon icon={Search} size="sm" />
        <span className="flex-1 truncate text-left">{t("shell:palette.trigger")}</span>
        {paletteKeys && <KbdSequence keys={paletteKeys} />}
      </button>
      <div className="flex items-center justify-end gap-1">
        <PanelToggles />
        <span className="bg-border mx-1 h-4 w-px" />
        <Tooltip content={t(`shell:github.${github}`)}>
          <span tabIndex={0} className="flex size-7 items-center justify-center rounded-md">
            <StatusDot
              tone={github === "connected" ? "success" : github === "error" ? "danger" : "neutral"}
              label={t(`shell:github.${github}`)}
            />
          </span>
        </Tooltip>
        <div className="relative">
          <IconButton icon={Bell} label={t("shell:notifications.open", { count: unread })} />
          {unread > 0 && (
            <Badge tone="accent" className="pointer-events-none absolute -top-0.5 -right-0.5">
              {unread}
            </Badge>
          )}
        </div>
      </div>
    </header>
  );
}
