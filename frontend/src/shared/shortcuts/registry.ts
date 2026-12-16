import { eventToCombo, isMac, parseSequence } from "@/shared/shortcuts/keys";

/**
 * Scopes, from the most general to the most specific. "terminal" captures
 * every key except the reserved global shortcuts.
 */
export type ShortcutScope = "global" | "view" | "dialog" | "terminal";

export interface ShortcutDefinition {
  id: string;
  /** Default keys, e.g. "Mod+K" or a chord "Mod+K Mod+S". */
  keys: string;
  scope: ShortcutScope;
  /** Translation key of the label shown in menus, tooltips and the help. */
  labelKey: string;
  run: () => void;
  /** Still works when a text field has the focus. */
  allowInInput?: boolean;
}

interface Registered extends ShortcutDefinition {
  sequence: string[];
}

export interface Conflict {
  keys: string;
  scope: ShortcutScope;
  ids: string[];
}

/** Global shortcuts that keep working inside the terminal. */
export const RESERVED_IN_TERMINAL = new Set([
  "palette.open",
  "shortcuts.help",
  "layout.toggleBottomPanel",
]);

const CHORD_TIMEOUT_MS = 1500;

export class ShortcutRegistry {
  private readonly shortcuts = new Map<string, Registered>();
  private pending: string[] = [];
  private pendingTimer: ReturnType<typeof setTimeout> | undefined;
  private readonly listeners = new Set<() => void>();
  private snapshot: ShortcutDefinition[] = [];

  constructor(private readonly mac = isMac()) {}

  register(definition: ShortcutDefinition): () => void {
    const entry = { ...definition, sequence: parseSequence(definition.keys, this.mac) };
    this.shortcuts.set(definition.id, entry);
    this.emit();
    return () => {
      if (this.shortcuts.get(definition.id) === entry) {
        this.shortcuts.delete(definition.id);
        this.emit();
      }
    };
  }

  /** Stable snapshot, suitable for useSyncExternalStore. */
  list(): ShortcutDefinition[] {
    return this.snapshot;
  }

  get(id: string): ShortcutDefinition | undefined {
    return this.shortcuts.get(id);
  }

  /** Shortcuts of the same scope that share keys, or where one is a prefix of a chord. */
  conflicts(): Conflict[] {
    const groups = new Map<string, Registered[]>();
    for (const s of this.shortcuts.values()) {
      const key = `${s.scope} ${s.sequence[0] ?? ""}`;
      groups.set(key, [...(groups.get(key) ?? []), s]);
    }
    const result: Conflict[] = [];
    for (const group of groups.values()) {
      for (let i = 0; i < group.length; i++) {
        for (let j = i + 1; j < group.length; j++) {
          const a = group[i];
          const b = group[j];
          if (!a || !b) continue;
          const shorter = a.sequence.length <= b.sequence.length ? a : b;
          const longer = shorter === a ? b : a;
          if (shorter.sequence.every((combo, k) => longer.sequence[k] === combo)) {
            result.push({ keys: shorter.keys, scope: a.scope, ids: [a.id, b.id] });
          }
        }
      }
    }
    return result;
  }

  /**
   * Handles a key press for the active scopes (most specific last). Returns
   * true when the event was consumed.
   */
  handle(
    event: KeyboardEvent,
    activeScopes: readonly ShortcutScope[],
    inTextField = false,
  ): boolean {
    const combo = eventToCombo(event);
    if (!combo) {
      return false;
    }
    const typed = [...this.pending, combo];
    const innermost = activeScopes[activeScopes.length - 1] ?? "global";
    const candidates = [...this.shortcuts.values()].filter((s) => {
      if (!activeScopes.includes(s.scope)) return false;
      if (innermost === "terminal" && s.scope !== "terminal" && !RESERVED_IN_TERMINAL.has(s.id)) {
        return false;
      }
      if (
        inTextField &&
        !s.allowInInput &&
        !s.sequence[0]?.includes("ctrl") &&
        !s.sequence[0]?.includes("meta")
      ) {
        return false;
      }
      return typed.every((c, i) => s.sequence[i] === c);
    });

    if (candidates.length === 0) {
      const hadPending = this.pending.length > 0;
      this.resetPending();
      return hadPending;
    }

    const exact = candidates
      .filter((s) => s.sequence.length === typed.length)
      .sort((a, b) => activeScopes.indexOf(b.scope) - activeScopes.indexOf(a.scope));
    const longer = candidates.some((s) => s.sequence.length > typed.length);

    if (exact[0] && !longer) {
      this.resetPending();
      exact[0].run();
      return true;
    }
    this.pending = typed;
    clearTimeout(this.pendingTimer);
    this.pendingTimer = setTimeout(() => {
      const pendingExact = exact[0];
      this.resetPending();
      pendingExact?.run();
    }, CHORD_TIMEOUT_MS);
    return true;
  }

  /**
   * Whether a key press starts a global shortcut reserved in the terminal:
   * the terminal must let it through instead of sending it to the shell.
   */
  isReservedInTerminal(event: KeyboardEvent): boolean {
    const combo = eventToCombo(event);
    if (!combo) return false;
    return [...this.shortcuts.values()].some(
      (s) => RESERVED_IN_TERMINAL.has(s.id) && s.sequence[0] === combo,
    );
  }

  /** Shortcuts of the terminal itself (tabs, panes, search): xterm.js lets them through. */
  isTerminalShortcut(event: KeyboardEvent): boolean {
    if (event.type !== "keydown") return false;
    const combo = eventToCombo(event);
    if (!combo) return false;
    return [...this.shortcuts.values()].some(
      (s) => s.scope === "terminal" && s.sequence[0] === combo,
    );
  }

  /** Keys typed so far in an unfinished chord. */
  pendingKeys(): readonly string[] {
    return this.pending;
  }

  subscribe(listener: () => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  private resetPending() {
    this.pending = [];
    clearTimeout(this.pendingTimer);
    this.pendingTimer = undefined;
  }

  private emit() {
    this.snapshot = [...this.shortcuts.values()];
    for (const listener of this.listeners) listener();
  }
}

export const shortcuts = new ShortcutRegistry();
