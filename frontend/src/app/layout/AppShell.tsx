import { Outlet, useRouterState } from "@tanstack/react-router";
import { useEffect } from "react";
import {
  Group,
  Panel,
  type PanelSize,
  Separator,
  useDefaultLayout,
  usePanelRef,
} from "react-resizable-panels";

import { useAppCommands } from "@/app/commands";
import { CustomizeSidebarDialog } from "@/app/layout/CustomizeSidebarDialog";
import { bindPanel, type PanelId, usePanelState } from "@/app/layout/panels";
import { ShortcutsHelp } from "@/app/layout/ShortcutsHelp";
import { Sidebar } from "@/app/layout/Sidebar";
import { BottomPanel, RightPanel } from "@/app/layout/SidePanels";
import { StatusBar } from "@/app/layout/StatusBar";
import { Topbar } from "@/app/layout/Topbar";
import { BranchPicker } from "@/features/git";
import { ConnectDialog, ExternalLinkDialog } from "@/features/github";
import { GoToProject } from "@/features/projects";
import { CommandPalette } from "@/features/search";
import { ConsentDialog, TerminalDialogs, TerminalPaletteEntries } from "@/features/terminal";
import { useKeyboardShortcuts } from "@/shared/shortcuts";
import { OfflineBanner, Toaster } from "@/shared/ui";

const SIDEBAR_COLLAPSED = 48;

const SEPARATOR =
  "relative bg-border transition-colors duration-fast data-[separator=hover]:bg-accent data-[separator=active]:bg-accent focus-visible:bg-accent focus-visible:outline-none aria-[orientation=vertical]:w-px aria-[orientation=horizontal]:h-px";

function useBoundPanel(id: PanelId) {
  const ref = usePanelRef();
  useEffect(() => {
    bindPanel(id, ref.current);
    usePanelState.setState({ [id]: ref.current?.isCollapsed() ?? false });
    return () => {
      bindPanel(id, null);
    };
  }, [id, ref]);
  const onResize = (size: PanelSize) => {
    const collapsed = id === "sidebar" ? size.inPixels <= SIDEBAR_COLLAPSED + 1 : size.inPixels < 1;
    if (usePanelState.getState()[id] !== collapsed) usePanelState.setState({ [id]: collapsed });
  };
  return { panelRef: ref, onResize };
}

/** Sidebar, topbar, content, bottom and right panels, status bar. Sizes are persisted. */
export function AppShell() {
  useKeyboardShortcuts();
  useAppCommands();
  const pathname = useRouterState({ select: (state) => state.location.pathname });
  const sidebarCollapsed = usePanelState((state) => state.sidebar);
  const main = useDefaultLayout({ id: "nexora.layout.main", storage: localStorage });
  const workspace = useDefaultLayout({ id: "nexora.layout.workspace", storage: localStorage });
  const sidebar = useBoundPanel("sidebar");
  const bottom = useBoundPanel("bottom");
  const right = useBoundPanel("right");

  return (
    <div className="bg-bg text-fg flex h-full flex-col">
      <Topbar />
      <OfflineBanner />
      <Group
        orientation="horizontal"
        className="min-h-0 flex-1"
        defaultLayout={main.defaultLayout}
        onLayoutChanged={main.onLayoutChanged}
      >
        <Panel
          id="sidebar"
          collapsible
          collapsedSize={SIDEBAR_COLLAPSED}
          minSize={160}
          maxSize={360}
          defaultSize={208}
          groupResizeBehavior="preserve-pixel-size"
          {...sidebar}
        >
          <Sidebar collapsed={sidebarCollapsed} />
        </Panel>
        <Separator className={SEPARATOR} />
        <Panel id="workspace" minSize={320}>
          <Group
            orientation="vertical"
            defaultLayout={workspace.defaultLayout}
            onLayoutChanged={workspace.onLayoutChanged}
          >
            <Panel id="content" minSize={160}>
              <main key={pathname} className="nx-fade-in h-full overflow-auto">
                <Outlet />
              </main>
            </Panel>
            <Separator className={SEPARATOR} />
            <Panel
              id="bottom"
              collapsible
              collapsedSize={0}
              minSize={120}
              defaultSize={0}
              groupResizeBehavior="preserve-pixel-size"
              {...bottom}
            >
              <BottomPanel />
            </Panel>
          </Group>
        </Panel>
        <Separator className={SEPARATOR} />
        <Panel
          id="right"
          collapsible
          collapsedSize={0}
          minSize={240}
          maxSize={480}
          defaultSize={0}
          groupResizeBehavior="preserve-pixel-size"
          {...right}
        >
          <RightPanel />
        </Panel>
      </Group>
      <StatusBar />
      <Toaster />
      <CommandPalette />
      <GoToProject />
      <BranchPicker />
      <ConnectDialog />
      <ExternalLinkDialog />
      <TerminalDialogs />
      <ConsentDialog />
      <TerminalPaletteEntries />
      <ShortcutsHelp />
      <CustomizeSidebarDialog />
    </div>
  );
}
