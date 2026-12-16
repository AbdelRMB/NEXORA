import i18n from "@/shared/i18n";
import {
  ipc,
  type SettingValues,
  type TerminalRunRequest,
  type TerminalSavedSession,
  type TerminalSession,
} from "@/shared/lib/ipc";
import { useStatus } from "@/shared/state/status";

import {
  DEFAULT_PREFERENCES,
  readPreferences,
  TerminalInstance,
  type TerminalPreferences,
} from "./instance";
import { type Direction, findLeaf, leaves, mapSessions, type Pane, sessionsOf } from "./layout";
import {
  activeSessionId,
  type SessionInfo,
  type Tab,
  terminalsState,
  toInfo,
  useTerminals,
} from "./store";

/** Size of a terminal opened before it is laid out (fit resizes it). */
const DEFAULT_COLS = 80;
const DEFAULT_ROWS = 24;
/** Activity of the terminals is read this often while one is shown. */
const ACTIVITY_MS = 2000;
/** The layout is saved this long after the last change. */
const SAVE_DELAY_MS = 1000;
/** The screens are saved this often (and when the page is hidden). */
const CONTENT_SAVE_MS = 60_000;

export type Placement = "tab" | "row" | "column";

export interface OpenOptions {
  shellId?: string | undefined;
  projectId?: string | undefined;
  profileId?: string | undefined;
  title?: string | undefined;
  placement?: Placement | undefined;
}

interface SavedLayout {
  tabs: { root: Pane; activePane: string }[];
  active: number;
}

/**
 * The terminals: their xterm.js instances, the stream connections, the
 * tabs and splits, the restoration and the saved layout.
 */
export class TerminalManager {
  private instances = new Map<string, TerminalInstance>();
  private onError: (error: unknown) => void = () => undefined;
  private initialising: Promise<void> | null = null;
  private activityTimer: ReturnType<typeof setInterval> | undefined;
  private saveTimer: ReturnType<typeof setTimeout> | undefined;
  private contentTimer: ReturnType<typeof setInterval> | undefined;
  private unsubscribe: (() => void) | null = null;
  private restoreContent = true;

  setErrorHandler(handler: (error: unknown) => void): void {
    this.onError = handler;
  }

  instance(sessionId: string): TerminalInstance | undefined {
    return this.instances.get(sessionId);
  }

  applySettings(values: SettingValues): void {
    TerminalInstance.setPreferences(readPreferences(values), this.instances.values());
  }

  applyPreferences(prefs: TerminalPreferences = DEFAULT_PREFERENCES): void {
    TerminalInstance.setPreferences(prefs, this.instances.values());
  }

  applyTheme(): void {
    for (const i of this.instances.values()) i.applyTheme();
  }

  private makeInstance(info: SessionInfo): TerminalInstance {
    const id = info.id;
    const inst = new TerminalInstance(id, {
      exit: (code) => {
        terminalsState.updateSession(id, {
          status: "exited",
          exitCode: code,
          busy: false,
          program: "",
        });
      },
      lost: () => {
        terminalsState.updateSession(id, { status: "lost" });
      },
      output: () => {
        if (!this.instances.get(id)?.isVisible()) {
          const current = useTerminals.getState().sessions[id];
          if (current && !current.unread) terminalsState.updateSession(id, { unread: true });
        }
      },
      confirmPaste: (text) => {
        useTerminals.setState({ pendingPaste: { sessionId: id, text } });
      },
      error: (error) => {
        this.onError(error);
      },
    });
    this.instances.set(id, inst);
    return inst;
  }

  /** Adds an opened terminal to the layout and connects it. */
  private adopt(session: TerminalSession, placement: Placement, restoredContent?: string): string {
    const info = toInfo(session, restoredContent !== undefined);
    terminalsState.addSession(info);
    const inst = this.makeInstance(info);
    if (restoredContent) inst.writeRestored(restoredContent, i18n.t("terminal:restored"));
    inst.connect(false);
    if (placement === "tab" || !useTerminals.getState().activeTab)
      terminalsState.addTab(session.id);
    else terminalsState.splitActive(placement, session.id);
    this.started();
    return session.id;
  }

  private size(): { cols: number; rows: number } {
    const active = activeSessionId();
    const inst = active ? this.instances.get(active) : undefined;
    return inst && inst.cols > 1
      ? { cols: inst.cols, rows: inst.rows }
      : { cols: DEFAULT_COLS, rows: DEFAULT_ROWS };
  }

  /** Opens a terminal (default shell, or a shell or a profile). */
  async open(options: OpenOptions = {}): Promise<string | null> {
    const { cols, rows } = this.size();
    try {
      const session = await ipc.terminal.open({
        shellId: options.shellId ?? "",
        projectId: options.projectId ?? "",
        profileId: options.profileId ?? "",
        title: options.title ?? "",
        cols,
        rows,
      });
      return this.adopt(session, options.placement ?? "tab");
    } catch (error) {
      this.onError(error);
      return null;
    }
  }

  /** Opens a terminal in a project and shows the bottom panel. */
  async openInProject(project: { id: string; title: string }): Promise<void> {
    this.reveal();
    const id = await this.open({ projectId: project.id });
    if (id) this.instances.get(id)?.focus();
  }

  /** Asks the shell to show the bottom panel. */
  reveal(): void {
    useTerminals.setState((s) => ({ revealRequest: s.revealRequest + 1 }));
  }

  /** Runs a saved command or a suggestion the user approved. */
  async run(req: Omit<TerminalRunRequest, "cols" | "rows" | "sessionId">): Promise<void> {
    const { cols, rows } = this.size();
    const sessionId = activeSessionId() ?? "";
    const session = await ipc.terminal.runCommand({ ...req, cols, rows, sessionId });
    this.reveal();
    if (req.target === "active" && this.instances.has(session.id)) {
      this.instances.get(session.id)?.focus();
      return;
    }
    this.adopt(session, "tab");
  }

  /** Closes a terminal; a running program needs a confirmation first. */
  async close(sessionId: string, force = false): Promise<void> {
    const info = useTerminals.getState().sessions[sessionId];
    if (!force && info?.status === "running") {
      const activity = await ipc.terminal.activity().catch(() => []);
      const mine = activity.find((a) => a.id === sessionId);
      if (mine?.busy) {
        useTerminals.setState({
          confirmation: { kind: "closeSession", sessionId, program: mine.program },
        });
        return;
      }
    }
    await ipc.terminal.close(sessionId).catch(() => undefined);
    this.instances.get(sessionId)?.dispose();
    this.instances.delete(sessionId);
    terminalsState.removeSession(sessionId);
    this.started();
  }

  /** Closes every terminal of a tab. */
  async closeTab(tabId: string): Promise<void> {
    const tab = useTerminals.getState().tabs.find((t) => t.id === tabId);
    if (!tab) return;
    for (const id of sessionsOf(tab.root)) await this.close(id);
  }

  /** Opens the same terminal again (same shell, profile, project, folder). */
  async duplicate(sessionId: string, placement: Placement = "tab"): Promise<void> {
    const info = useTerminals.getState().sessions[sessionId];
    if (!info) return;
    await this.open({
      shellId: info.shellId,
      projectId: info.projectId,
      profileId: info.profileId,
      title: info.title,
      placement,
    });
  }

  /** Replaces an ended terminal by a new one in the same pane. */
  async restart(sessionId: string): Promise<void> {
    const state = useTerminals.getState();
    const info = state.sessions[sessionId];
    if (!info) return;
    const { cols, rows } = this.size();
    try {
      const session = await ipc.terminal.open({
        shellId: info.shellId,
        projectId: info.projectId,
        profileId: info.profileId,
        title: info.title,
        cols,
        rows,
      });
      const fresh = toInfo(session);
      terminalsState.addSession(fresh);
      this.makeInstance(fresh).connect(false);
      // The new terminal takes the place of the old one.
      for (const tab of useTerminals.getState().tabs) {
        const root = mapSessions(tab.root, (id) => (id === sessionId ? session.id : id));
        if (root) terminalsState.setRoot(tab.id, root);
      }
      await ipc.terminal.close(sessionId).catch(() => undefined);
      this.instances.get(sessionId)?.dispose();
      this.instances.delete(sessionId);
      useTerminals.setState((s) => {
        const sessions = { ...s.sessions };
        Reflect.deleteProperty(sessions, sessionId);
        return { sessions };
      });
      this.started();
    } catch (error) {
      this.onError(error);
    }
  }

  async rename(sessionId: string, title: string): Promise<void> {
    try {
      await ipc.terminal.rename(sessionId, title);
      terminalsState.updateSession(sessionId, { title: title.trim() });
      this.scheduleSave();
    } catch (error) {
      this.onError(error);
    }
  }

  split(direction: Direction): Promise<string | null> {
    const active = activeSessionId();
    const info = active ? useTerminals.getState().sessions[active] : undefined;
    return this.open({
      shellId: info?.shellId,
      projectId: info?.projectId,
      profileId: info?.profileId,
      placement: direction,
    });
  }

  /** Reattaches after a page reload, or restores the saved terminals. Once. */
  init(): Promise<void> {
    this.initialising ??= this.doInit().finally(() => {
      useTerminals.setState({ ready: true });
      this.watch();
    });
    return this.initialising;
  }

  private async doInit(): Promise<void> {
    const [live, saved] = await Promise.all([
      ipc.terminal.sessions().catch(() => []),
      ipc.terminal.layout().catch(() => null),
    ]);
    this.restoreContent = saved?.restoreContent ?? true;
    const layout = parseLayout(saved?.layout ?? "");
    if (live.length > 0) {
      // The page was reloaded: the shells still run.
      for (const s of live) {
        terminalsState.addSession(toInfo(s));
        this.makeInstance(toInfo(s)).connect(true);
      }
      const known = new Set(live.map((s) => s.id));
      this.rebuild(
        layout,
        (id) => (known.has(id) ? id : null),
        live.map((s) => s.id),
      );
      this.started();
      return;
    }
    const savedSessions = saved?.sessions ?? [];
    if (!saved?.restore || savedSessions.length === 0) return;
    const map = new Map<string, string>();
    for (const x of savedSessions) {
      if (x.exited) continue;
      try {
        const session = await ipc.terminal.restore(x, DEFAULT_COLS, DEFAULT_ROWS);
        map.set(x.id, session.id);
        const info = toInfo(session, true);
        terminalsState.addSession(info);
        const inst = this.makeInstance(info);
        if (saved.restoreContent && x.content !== "")
          inst.writeRestored(x.content, i18n.t("terminal:restored"));
        inst.connect(false);
      } catch (error) {
        this.onError(error);
      }
    }
    this.rebuild(layout, (id) => map.get(id) ?? null, [...map.values()]);
    this.started();
  }

  /** Rebuilds the tabs from a saved layout; unknown terminals get a tab each. */
  private rebuild(
    layout: SavedLayout | null,
    map: (id: string) => string | null,
    all: string[],
  ): void {
    const tabs: Tab[] = [];
    const placed = new Set<string>();
    for (const t of layout?.tabs ?? []) {
      const root = mapSessions(t.root, map);
      if (!root) continue;
      for (const id of sessionsOf(root)) placed.add(id);
      tabs.push({
        id: `tab-restored-${String(tabs.length)}`,
        root,
        activePane: findLeaf(root, t.activePane) ? t.activePane : (leaves(root)[0]?.id ?? ""),
        zoomed: null,
      });
    }
    terminalsState.setTabs(tabs, tabs[layout?.active ?? 0]?.id ?? null);
    for (const id of all) if (!placed.has(id)) terminalsState.addTab(id);
  }

  /** Activity polling and saving start with the first terminal. */
  private started(): void {
    const running = Object.values(useTerminals.getState().sessions).filter(
      (s) => s.status === "running",
    ).length;
    if (useStatus.getState().terminals !== running) useStatus.setState({ terminals: running });
    this.scheduleSave();
  }

  private watch(): void {
    if (this.unsubscribe) return;
    this.unsubscribe = useTerminals.subscribe((state, prev) => {
      if (state.tabs !== prev.tabs || state.activeTab !== prev.activeTab) this.scheduleSave();
      if (state.sessions !== prev.sessions) {
        const running = Object.values(state.sessions).filter((s) => s.status === "running").length;
        if (useStatus.getState().terminals !== running) useStatus.setState({ terminals: running });
      }
    });
    this.activityTimer = setInterval(() => {
      void this.pollActivity();
    }, ACTIVITY_MS);
    this.contentTimer = setInterval(() => {
      void this.save(true);
    }, CONTENT_SAVE_MS);
    document.addEventListener("visibilitychange", this.onHidden);
  }

  private onHidden = (): void => {
    if (document.visibilityState === "hidden") void this.save(true);
  };

  /** Reads which terminals run a program, while one is shown. */
  async pollActivity(): Promise<void> {
    const state = useTerminals.getState();
    if (state.owner === null || Object.keys(state.sessions).length === 0) return;
    const list = await ipc.terminal.activity().catch(() => []);
    for (const a of list) {
      const current = useTerminals.getState().sessions[a.id];
      if (current && (current.busy !== a.busy || current.program !== a.program)) {
        terminalsState.updateSession(a.id, { busy: a.busy, program: a.program });
      }
    }
  }

  private scheduleSave(): void {
    clearTimeout(this.saveTimer);
    this.saveTimer = setTimeout(() => {
      void this.save(false);
    }, SAVE_DELAY_MS);
  }

  /** Saves the tabs and their terminals; withContent adds their screens. */
  async save(withContent: boolean): Promise<void> {
    const state = useTerminals.getState();
    const layout: SavedLayout = {
      tabs: state.tabs.map((t) => ({ root: t.root, activePane: t.activePane })),
      active: Math.max(
        0,
        state.tabs.findIndex((t) => t.id === state.activeTab),
      ),
    };
    const sessions: TerminalSavedSession[] = [];
    for (const t of state.tabs) {
      for (const id of sessionsOf(t.root)) {
        const info = state.sessions[id];
        if (!info || info.runsCommand) continue; // a command never runs again
        sessions.push({
          id,
          title: info.title,
          shellId: info.shellId,
          profileId: info.profileId,
          projectId: info.projectId,
          dir: info.dir,
          exited: info.status !== "running",
          content:
            withContent && this.restoreContent
              ? (this.instances.get(id)?.serialize() ?? "").slice(-500_000)
              : "",
        });
      }
    }
    await ipc.terminal
      .saveLayout(JSON.stringify(layout), sessions.slice(0, 50))
      .catch(() => undefined);
  }

  /** The user confirmed: closes a busy terminal, or the application. */
  async confirm(): Promise<void> {
    const c = useTerminals.getState().confirmation;
    useTerminals.setState({ confirmation: null });
    if (c?.kind === "closeSession") await this.close(c.sessionId, true);
    if (c?.kind === "closeApp") {
      await this.save(true);
      await ipc.terminal.confirmClose().catch(() => undefined);
    }
  }

  cancelConfirmation(): void {
    useTerminals.setState({ confirmation: null });
  }

  confirmPaste(): void {
    const p = useTerminals.getState().pendingPaste;
    useTerminals.setState({ pendingPaste: null });
    if (p) this.instances.get(p.sessionId)?.pasteConfirmed(p.text);
  }

  cancelPaste(): void {
    const p = useTerminals.getState().pendingPaste;
    useTerminals.setState({ pendingPaste: null });
    if (p) this.instances.get(p.sessionId)?.focus();
  }

  /** Forgets everything (tests). */
  reset(): void {
    clearInterval(this.activityTimer);
    clearInterval(this.contentTimer);
    clearTimeout(this.saveTimer);
    document.removeEventListener("visibilitychange", this.onHidden);
    this.unsubscribe?.();
    this.unsubscribe = null;
    for (const i of this.instances.values()) i.dispose();
    this.instances.clear();
    this.initialising = null;
    this.onError = () => undefined;
    this.restoreContent = true;
    TerminalInstance.resetPreferences();
    terminalsState.reset();
  }
}

function parseLayout(raw: string): SavedLayout | null {
  if (raw === "") return null;
  try {
    const v = JSON.parse(raw) as SavedLayout;
    return Array.isArray(v.tabs) ? v : null;
  } catch {
    return null;
  }
}

export const terminalManager = new TerminalManager();
/** Former name, kept for the callers of the prototype. */
export const terminalController = terminalManager;
