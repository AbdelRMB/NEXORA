import { useQuery } from "@tanstack/react-query";
import { Columns2, Maximize2, Minimize2, Rows2, Search, SquareTerminal } from "lucide-react";
import { useEffect, useMemo, useRef } from "react";
import { useTranslation } from "react-i18next";

import { ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { useShortcut } from "@/shared/shortcuts";
import { Button, EmptyState, IconButton } from "@/shared/ui";

import { findLeaf, sessionsOf } from "../layout";
import { terminalManager } from "../manager";
import { activeSessionId, tabsOf, terminalsState, useTerminals } from "../store";
import { NewTerminalMenu } from "./NewTerminalMenu";
import { SplitView } from "./SplitView";
import { TabStrip } from "./TabStrip";

/**
 * Tabs and splits of terminals. The same terminals show in the bottom
 * panel, the Terminals view and the tab of a project (filtered on it): the
 * surface seen last displays them, the others offer to show them here.
 */
export function TerminalWorkspace({
  surface,
  projectId,
  visible = true,
  autoStart = false,
}: {
  surface: string;
  projectId?: string | undefined;
  visible?: boolean;
  /** Opens a terminal when the first one is needed (bottom panel). */
  autoStart?: boolean;
}) {
  const { t } = useTranslation();
  const owner = useTerminals((s) => s.owner);
  const ready = useTerminals((s) => s.ready);
  const allTabs = useTerminals((s) => s.tabs);
  const sessions = useTerminals((s) => s.sessions);
  const activeTabId = useTerminals((s) => s.activeTab);
  const tabs = useMemo(
    () => tabsOf({ ...useTerminals.getState(), tabs: allTabs, sessions }, projectId),
    [allTabs, sessions, projectId],
  );
  const active = tabs.find((x) => x.id === activeTabId) ?? tabs[0];
  const mine = owner === surface;
  const shells = useQuery({
    queryKey: queryKeys.terminal.shells(),
    queryFn: ipc.terminal.shells,
    staleTime: Infinity,
  });
  const noShell = shells.data !== undefined && !shells.data.some((x) => x.errorCode === "");

  useEffect(() => {
    void terminalManager.init();
  }, []);

  useEffect(() => {
    if (!visible) return;
    terminalsState.claim(surface);
    return () => {
      terminalsState.release(surface);
    };
  }, [surface, visible]);

  // The active tab is one of this surface (a project shows its own).
  useEffect(() => {
    if (mine && active && active.id !== activeTabId) terminalsState.selectTab(active.id);
  }, [mine, active, activeTabId]);

  // Opening the panel with nothing to show starts a terminal; giving the
  // terminals back from another surface does not.
  const wantsStart = useRef(false);
  useEffect(() => {
    wantsStart.current = autoStart && visible;
  }, [autoStart, visible]);
  useEffect(() => {
    if (!wantsStart.current || !ready || noShell || shells.data === undefined) return;
    wantsStart.current = false;
    if (mine && tabs.length === 0) void terminalManager.open({ projectId });
  }, [visible, ready, mine, noShell, shells.data, tabs.length, projectId]);

  const ids = tabs.map((x) => x.id);
  const enabled = mine && visible;
  useShortcut(
    enabled
      ? {
          id: "terminal.newTab",
          keys: "Mod+Shift+T",
          scope: "terminal",
          labelKey: "terminal:shortcuts.newTab",
          run: () => void terminalManager.open({ projectId }),
        }
      : null,
  );
  useShortcut(
    enabled
      ? {
          id: "terminal.nextTab",
          keys: "Ctrl+Tab",
          scope: "terminal",
          labelKey: "terminal:shortcuts.nextTab",
          run: () => {
            terminalsState.cycleTab(ids, 1);
          },
        }
      : null,
  );
  useShortcut(
    enabled
      ? {
          id: "terminal.previousTab",
          keys: "Ctrl+Shift+Tab",
          scope: "terminal",
          labelKey: "terminal:shortcuts.previousTab",
          run: () => {
            terminalsState.cycleTab(ids, -1);
          },
        }
      : null,
  );
  useShortcut(
    enabled
      ? {
          id: "terminal.find",
          keys: "Mod+F",
          scope: "terminal",
          labelKey: "terminal:shortcuts.find",
          run: () => {
            useTerminals.setState({ searching: activeSessionId() });
          },
        }
      : null,
  );
  useShortcut(
    enabled
      ? {
          id: "terminal.paneLeft",
          keys: "Alt+ArrowLeft",
          scope: "terminal",
          labelKey: "terminal:shortcuts.paneLeft",
          run: () => {
            terminalsState.moveFocus("left");
          },
        }
      : null,
  );
  useShortcut(
    enabled
      ? {
          id: "terminal.paneRight",
          keys: "Alt+ArrowRight",
          scope: "terminal",
          labelKey: "terminal:shortcuts.paneRight",
          run: () => {
            terminalsState.moveFocus("right");
          },
        }
      : null,
  );
  useShortcut(
    enabled
      ? {
          id: "terminal.paneUp",
          keys: "Alt+ArrowUp",
          scope: "terminal",
          labelKey: "terminal:shortcuts.paneUp",
          run: () => {
            terminalsState.moveFocus("up");
          },
        }
      : null,
  );
  useShortcut(
    enabled
      ? {
          id: "terminal.paneDown",
          keys: "Alt+ArrowDown",
          scope: "terminal",
          labelKey: "terminal:shortcuts.paneDown",
          run: () => {
            terminalsState.moveFocus("down");
          },
        }
      : null,
  );
  useShortcut(
    enabled
      ? {
          id: "terminal.zoom",
          keys: "Mod+Shift+Enter",
          scope: "terminal",
          labelKey: "terminal:shortcuts.zoom",
          run: () => {
            terminalsState.toggleZoom();
          },
        }
      : null,
  );
  useShortcut(
    enabled
      ? {
          id: "terminal.closePane",
          keys: "Mod+Shift+W",
          scope: "terminal",
          labelKey: "terminal:shortcuts.closePane",
          run: () => {
            const id = activeSessionId();
            if (id) void terminalManager.close(id);
          },
        }
      : null,
  );

  if (!visible) return null;
  if (!mine) {
    return (
      <EmptyState
        icon={SquareTerminal}
        title={t("terminal:elsewhere")}
        action={
          <Button
            size="sm"
            onClick={() => {
              terminalsState.claim(surface);
            }}
          >
            {t("terminal:showHere")}
          </Button>
        }
        className="h-full"
      />
    );
  }
  const split = active ? sessionsOf(active.root).length > 1 : false;
  const activeLeaf = active ? findLeaf(active.root, active.activePane) : null;
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-border bg-bg-subtle flex h-8 shrink-0 items-center border-b">
        <TabStrip tabs={tabs} activeTab={active?.id ?? null} />
        <div className="flex shrink-0 items-center gap-0.5 px-1">
          <NewTerminalMenu projectId={projectId} />
          <IconButton
            size="xs"
            icon={Columns2}
            label={t("terminal:tabs.splitRight")}
            disabled={!active}
            onClick={() => void terminalManager.split("row")}
          />
          <IconButton
            size="xs"
            icon={Rows2}
            label={t("terminal:tabs.splitDown")}
            disabled={!active}
            onClick={() => void terminalManager.split("column")}
          />
          {split && (
            <IconButton
              size="xs"
              icon={active?.zoomed ? Minimize2 : Maximize2}
              label={active?.zoomed ? t("terminal:tabs.restoreSize") : t("terminal:tabs.zoom")}
              onClick={() => {
                terminalsState.toggleZoom();
              }}
            />
          )}
          <IconButton
            size="xs"
            icon={Search}
            label={t("terminal:search.open")}
            disabled={!activeLeaf}
            onClick={() => {
              useTerminals.setState({ searching: activeLeaf?.sessionId ?? null });
            }}
          />
        </div>
      </div>
      <div className="min-h-0 flex-1">
        {active ? (
          <SplitView
            key={active.id}
            pane={active.root}
            activePane={active.activePane}
            zoomed={active.zoomed}
          />
        ) : (
          <EmptyState
            icon={SquareTerminal}
            title={
              noShell
                ? t("terminal:status.noShell")
                : ready
                  ? t("terminal:empty")
                  : t("terminal:status.starting")
            }
            action={
              ready && !noShell ? (
                <Button
                  size="sm"
                  variant="primary"
                  icon={SquareTerminal}
                  onClick={() => void terminalManager.open({ projectId })}
                >
                  {t("terminal:new.default")}
                </Button>
              ) : undefined
            }
            className="h-full"
          />
        )}
      </div>
    </div>
  );
}
