import { PanelRight, SquareTerminal, X } from "lucide-react";
import { type ReactNode, useEffect } from "react";
import { useTranslation } from "react-i18next";

import { openPanel, type PanelId, togglePanel, usePanelState } from "@/app/layout/panels";
import { TerminalPanel, useTerminals } from "@/features/terminal";
import { useShortcutKeys } from "@/shared/shortcuts";
import { EmptyState, Icon, IconButton, type LucideIcon } from "@/shared/ui";

function PanelFrame({
  id,
  icon,
  title,
  shortcutId,
  children,
}: {
  id: PanelId;
  icon: LucideIcon;
  title: string;
  shortcutId: string;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const keys = useShortcutKeys(shortcutId);
  return (
    <section aria-label={title} className="bg-bg-subtle flex h-full flex-col">
      <header className="border-border flex h-8 shrink-0 items-center gap-2 border-b pr-1 pl-3">
        <Icon icon={icon} size="sm" className="text-muted" />
        <h2 className="text-muted flex-1 text-xs font-semibold">{title}</h2>
        <IconButton
          icon={X}
          size="xs"
          label={t("shell:panels.close")}
          shortcut={keys}
          onClick={() => {
            togglePanel(id);
          }}
        />
      </header>
      <div className="min-h-0 flex-1 overflow-hidden">{children}</div>
    </section>
  );
}

/** Bottom panel: the terminal. */
export function BottomPanel() {
  const { t } = useTranslation();
  const collapsed = usePanelState((state) => state.bottom);
  // "Open in terminal" (project menu) asks for the panel.
  const revealRequest = useTerminals((state) => state.revealRequest);
  useEffect(() => {
    if (revealRequest > 0) openPanel("bottom");
  }, [revealRequest]);
  return (
    <PanelFrame
      id="bottom"
      icon={SquareTerminal}
      title={t("shell:panels.bottomTitle")}
      shortcutId="layout.toggleBottomPanel"
    >
      <TerminalPanel visible={!collapsed} />
    </PanelFrame>
  );
}

/** Right panel: details of the selected item. */
export function RightPanel() {
  const { t } = useTranslation();
  return (
    <PanelFrame
      id="right"
      icon={PanelRight}
      title={t("shell:panels.rightTitle")}
      shortcutId="layout.toggleRightPanel"
    >
      <EmptyState icon={PanelRight} title={t("shell:panels.rightEmpty")} className="h-full" />
    </PanelFrame>
  );
}
