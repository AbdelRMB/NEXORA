import { create } from "zustand";

import type { TerminalSession } from "@/shared/lib/ipc";

import {
  type Direction,
  findLeaf,
  leaf,
  leaves,
  type Move,
  neighbour,
  type Pane,
  remove,
  removeSession,
  sessionsOf,
  split,
} from "./layout";

export type SessionStatus = "running" | "exited" | "lost";

/** What the interface knows of a terminal. */
export interface SessionInfo {
  id: string;
  shellId: string;
  shellKind: string;
  title: string;
  projectId: string;
  profileId: string;
  commandId: string;
  dir: string;
  runsCommand: boolean;
  status: SessionStatus;
  exitCode: number | null;
  /** A program runs besides the shell; program is its name. */
  busy: boolean;
  program: string;
  /** Output arrived while the terminal was hidden. */
  unread: boolean;
  /** Reopened at startup from a saved terminal. */
  restored: boolean;
}

export interface Tab {
  id: string;
  root: Pane;
  activePane: string;
  /** A pane shown alone (temporarily). */
  zoomed: string | null;
}

/** A confirmation the interface waits for. */
export type Confirmation =
  | { kind: "closeSession"; sessionId: string; program: string }
  | { kind: "closeApp"; busy: number }
  | null;

export interface TerminalsState {
  sessions: Record<string, SessionInfo>;
  tabs: Tab[];
  activeTab: string | null;
  /** Text of a multi-line paste waiting for confirmation. */
  pendingPaste: { sessionId: string; text: string } | null;
  confirmation: Confirmation;
  /** The surface that displays the terminals (panel, view, project:<id>). */
  owner: string | null;
  /** Surfaces mounted and visible, the last one displays the terminals. */
  surfaces: string[];
  /** Incremented when the bottom panel should open. */
  revealRequest: number;
  /** The terminal whose search bar is open. */
  searching: string | null;
  /** Restoration done (or not needed). */
  ready: boolean;
}

export const INITIAL_STATE: TerminalsState = {
  sessions: {},
  tabs: [],
  activeTab: null,
  pendingPaste: null,
  confirmation: null,
  owner: null,
  surfaces: [],
  revealRequest: 0,
  searching: null,
  ready: false,
};

export const useTerminals = create<TerminalsState>(() => INITIAL_STATE);

let tabCounter = 0;
function tabId(): string {
  tabCounter += 1;
  return `tab-${String(Date.now())}-${String(tabCounter)}`;
}

export function toInfo(s: TerminalSession, restored = false): SessionInfo {
  return {
    id: s.id,
    shellId: s.shellId,
    shellKind: s.shellKind,
    title: s.title,
    projectId: s.projectId,
    profileId: s.profileId,
    commandId: s.commandId,
    dir: s.dir,
    runsCommand: s.runsCommand,
    status: s.exited ? "exited" : "running",
    exitCode: s.exited ? s.exitCode : null,
    busy: false,
    program: "",
    unread: false,
    restored,
  };
}

const set = (patch: Partial<TerminalsState> | ((s: TerminalsState) => Partial<TerminalsState>)) => {
  useTerminals.setState(patch);
};

/** Pure state changes; the manager drives the instances. */
export const terminalsState = {
  addSession(info: SessionInfo): void {
    set((s) => ({ sessions: { ...s.sessions, [info.id]: info } }));
  },
  updateSession(id: string, patch: Partial<SessionInfo>): void {
    set((s) => {
      const current = s.sessions[id];
      return current ? { sessions: { ...s.sessions, [id]: { ...current, ...patch } } } : {};
    });
  },
  /** A new tab showing one terminal, made active. */
  addTab(sessionId: string): string {
    const root = leaf(sessionId);
    const tab: Tab = { id: tabId(), root, activePane: root.id, zoomed: null };
    set((s) => ({ tabs: [...s.tabs, tab], activeTab: tab.id }));
    return tab.id;
  },
  /** Replaces the tabs (restoration). */
  setTabs(tabs: Tab[], activeTab: string | null): void {
    set({ tabs, activeTab: activeTab ?? tabs[0]?.id ?? null });
  },
  splitActive(direction: Direction, sessionId: string): void {
    set((s) => {
      const tab = s.tabs.find((t) => t.id === s.activeTab);
      if (!tab) return {};
      const { root, created } = split(tab.root, tab.activePane, direction, sessionId);
      return {
        tabs: s.tabs.map((t) =>
          t.id === tab.id ? { ...t, root, activePane: created, zoomed: null } : t,
        ),
      };
    });
  },
  /** Removes a terminal from every tab; empty tabs are closed. */
  removeSession(sessionId: string): void {
    set((s) => {
      const tabs: Tab[] = [];
      for (const t of s.tabs) {
        const root = removeSession(t.root, sessionId);
        if (!root) continue;
        const stillActive = findLeaf(root, t.activePane);
        tabs.push({
          ...t,
          root,
          activePane: stillActive ? t.activePane : (leaves(root)[0]?.id ?? t.activePane),
          zoomed: t.zoomed && findLeaf(root, t.zoomed) ? t.zoomed : null,
        });
      }
      const sessions = { ...s.sessions };
      Reflect.deleteProperty(sessions, sessionId);
      const activeTab = tabs.some((t) => t.id === s.activeTab)
        ? s.activeTab
        : (tabs.at(-1)?.id ?? null);
      return {
        tabs,
        sessions,
        activeTab,
        searching: s.searching === sessionId ? null : s.searching,
      };
    });
  },
  /** Removes a pane, keeping its terminal for another tab (not used: closing a pane closes its terminal). */
  removePane(tabIdValue: string, pane: string): void {
    set((s) => ({
      tabs: s.tabs.flatMap((t) => {
        if (t.id !== tabIdValue) return [t];
        const root = remove(t.root, pane);
        return root ? [{ ...t, root, activePane: leaves(root)[0]?.id ?? t.activePane }] : [];
      }),
    }));
  },
  selectTab(id: string): void {
    set((s) => {
      const tab = s.tabs.find((t) => t.id === id);
      if (!tab) return {};
      const sessions = { ...s.sessions };
      for (const sid of sessionsOf(tab.root)) {
        const info = sessions[sid];
        if (info?.unread) sessions[sid] = { ...info, unread: false };
      }
      return { activeTab: id, sessions };
    });
  },
  focusPane(pane: string): void {
    set((s) => ({
      tabs: s.tabs.map((t) =>
        t.id === s.activeTab && findLeaf(t.root, pane) ? { ...t, activePane: pane } : t,
      ),
    }));
  },
  moveFocus(move: Move): string | null {
    const s = useTerminals.getState();
    const tab = s.tabs.find((t) => t.id === s.activeTab);
    if (!tab) return null;
    const next = neighbour(tab.root, tab.activePane, move);
    if (next) terminalsState.focusPane(next);
    return next;
  },
  toggleZoom(): void {
    set((s) => ({
      tabs: s.tabs.map((t) =>
        t.id === s.activeTab ? { ...t, zoomed: t.zoomed ? null : t.activePane } : t,
      ),
    }));
  },
  setRoot(tabIdValue: string, root: Pane): void {
    set((s) => ({ tabs: s.tabs.map((t) => (t.id === tabIdValue ? { ...t, root } : t)) }));
  },
  reorderTabs(ids: string[]): void {
    set((s) => ({ tabs: ids.flatMap((id) => s.tabs.filter((t) => t.id === id)) }));
  },
  /** Cycles through the tabs among ids (the tabs of a surface). */
  cycleTab(ids: string[], step: number): void {
    const s = useTerminals.getState();
    if (ids.length === 0) return;
    const i = Math.max(0, ids.indexOf(s.activeTab ?? ""));
    const next = ids[(i + step + ids.length) % ids.length];
    if (next) terminalsState.selectTab(next);
  },
  /** A surface becomes visible: it displays the terminals. */
  claim(surface: string): void {
    set((s) => {
      const surfaces = [...s.surfaces.filter((x) => x !== surface), surface];
      return { surfaces, owner: surface };
    });
  },
  release(surface: string): void {
    set((s) => {
      const surfaces = s.surfaces.filter((x) => x !== surface);
      return { surfaces, owner: surfaces.at(-1) ?? null };
    });
  },
  reset(): void {
    useTerminals.setState(INITIAL_STATE);
  },
};

/** The active terminal of the active tab. */
export function activeSessionId(state: TerminalsState = useTerminals.getState()): string | null {
  const tab = state.tabs.find((t) => t.id === state.activeTab);
  if (!tab) return null;
  return findLeaf(tab.root, tab.activePane)?.sessionId ?? null;
}

/** The tabs a surface shows: every tab, or those of a project. */
export function tabsOf(state: TerminalsState, projectId: string | undefined): Tab[] {
  if (!projectId) return state.tabs;
  return state.tabs.filter((t) =>
    sessionsOf(t.root).some((id) => state.sessions[id]?.projectId === projectId),
  );
}
