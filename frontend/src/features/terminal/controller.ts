import "@xterm/xterm/css/xterm.css";

import { FitAddon } from "@xterm/addon-fit";
import { SearchAddon } from "@xterm/addon-search";
import { SerializeAddon } from "@xterm/addon-serialize";
import { Unicode11Addon } from "@xterm/addon-unicode11";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { WebglAddon } from "@xterm/addon-webgl";
import { type ITerminalOptions, Terminal } from "@xterm/xterm";
import { create } from "zustand";

import { ipc, type SettingValues, type StreamSocket, type TerminalSession } from "@/shared/lib/ipc";
import { shortcuts } from "@/shared/shortcuts";
import { useStatus } from "@/shared/state/status";
import { terminalTheme } from "@/shared/theme/terminal";

import { ackFrame, binaryFrame, inputFrame, openFrame, parseFrame } from "./protocol";

export interface TerminalPreferences {
  fontFamily: string;
  fontSize: number;
  /** Percent of the font size. */
  lineHeight: number;
  cursorStyle: "block" | "bar" | "underline";
  cursorBlink: boolean;
  copyOnSelect: boolean;
  rightClick: "copyPaste" | "paste" | "none";
  warnMultilinePaste: boolean;
}

export const DEFAULT_PREFERENCES: TerminalPreferences = {
  fontFamily: "",
  fontSize: 13,
  lineHeight: 120,
  cursorStyle: "block",
  cursorBlink: true,
  copyOnSelect: false,
  rightClick: "copyPaste",
  warnMultilinePaste: true,
};

/** Reads the terminal settings, keeping the defaults for invalid values. */
export function readPreferences(values: SettingValues): TerminalPreferences {
  const pick = <T>(key: string, valid: (v: unknown) => v is T, fallback: T): T => {
    const value = values[`terminal.${key}`];
    return valid(value) ? value : fallback;
  };
  const isString = (v: unknown): v is string => typeof v === "string";
  const isNumber = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);
  const isBool = (v: unknown): v is boolean => typeof v === "boolean";
  const oneOf =
    <T extends string>(...options: T[]) =>
    (v: unknown): v is T =>
      options.includes(v as T);
  const d = DEFAULT_PREFERENCES;
  return {
    fontFamily: pick("fontFamily", isString, d.fontFamily),
    fontSize: pick("fontSize", isNumber, d.fontSize),
    lineHeight: pick("lineHeight", isNumber, d.lineHeight),
    cursorStyle: pick("cursorStyle", oneOf("block", "bar", "underline"), d.cursorStyle),
    cursorBlink: pick("cursorBlink", isBool, d.cursorBlink),
    copyOnSelect: pick("copyOnSelect", isBool, d.copyOnSelect),
    rightClick: pick("rightClick", oneOf("copyPaste", "paste", "none"), d.rightClick),
    warnMultilinePaste: pick("warnMultilinePaste", isBool, d.warnMultilinePaste),
  };
}

/** The monospace font of the interface (styles.css, --font-mono). */
const INTERFACE_FONT = '"JetBrains Mono Variable", "Cascadia Code", Consolas, monospace';

function terminalOptions(p: TerminalPreferences): ITerminalOptions {
  return {
    fontFamily: p.fontFamily.trim() === "" ? INTERFACE_FONT : p.fontFamily,
    fontSize: p.fontSize,
    lineHeight: p.lineHeight / 100,
    cursorStyle: p.cursorStyle,
    cursorBlink: p.cursorBlink,
  };
}

export type TerminalStatus = "idle" | "starting" | "running" | "exited" | "lost" | "failed";

export interface TerminalState {
  status: TerminalStatus;
  session: TerminalSession | null;
  exitCode: number | null;
  error: unknown;
  /** Text waiting for confirmation before being pasted (several lines). */
  pendingPaste: string | null;
}

export const useTerminal = create<TerminalState>(() => ({
  status: "idle",
  session: null,
  exitCode: null,
  error: null,
  pendingPaste: null,
}));

// The status bar counts the running terminals.
useTerminal.subscribe((state) => {
  const running = state.status === "running" ? 1 : 0;
  if (useStatus.getState().terminals !== running) useStatus.setState({ terminals: running });
});

/** Output bytes acknowledged at once, or after ACK_DELAY_MS. */
const ACK_THRESHOLD = 32 * 1024;
const ACK_DELAY_MS = 100;
/** The backend is told the new size once resizing stops. */
const RESIZE_DELAY_MS = 100;
const OPEN = 1;

/**
 * The single terminal of the prototype. The xterm.js instance lives here,
 * not in a component: closing the panel keeps the shell and its output.
 */
export class TerminalController {
  private term: Terminal | null = null;
  private fitAddon: FitAddon | null = null;
  private webgl: WebglAddon | null = null;
  private element: HTMLDivElement | null = null;
  private opened = false;
  private visible = false;
  private socket: StreamSocket | null = null;
  private unacked = 0;
  private ackTimer: ReturnType<typeof setTimeout> | undefined;
  private resizeTimer: ReturnType<typeof setTimeout> | undefined;
  private prefs: TerminalPreferences = DEFAULT_PREFERENCES;

  private container(): HTMLDivElement {
    if (!this.element) {
      this.element = document.createElement("div");
      this.element.className = "h-full w-full";
      this.element.addEventListener("contextmenu", (event) => {
        this.onContextMenu(event);
      });
      // Pastes from the system (Ctrl+V, Edit menu) go through the warning.
      this.element.addEventListener(
        "paste",
        (event) => {
          event.preventDefault();
          event.stopPropagation();
          this.paste(event.clipboardData?.getData("text/plain") ?? "");
        },
        true,
      );
    }
    return this.element;
  }

  private terminal(): Terminal {
    if (this.term) return this.term;
    const term = new Terminal({
      allowProposedApi: true,
      scrollback: 5000,
      theme: terminalTheme(),
      ...terminalOptions(this.prefs),
    });
    this.fitAddon = new FitAddon();
    term.loadAddon(this.fitAddon);
    term.loadAddon(new Unicode11Addon());
    term.unicode.activeVersion = "11";
    term.loadAddon(new SearchAddon());
    term.loadAddon(new SerializeAddon());
    term.loadAddon(
      new WebLinksAddon((_event, uri) => {
        void ipc.browser.openURL(uri);
      }),
    );
    term.onData((data) => {
      this.send(inputFrame(data));
    });
    term.onBinary((data) => {
      this.send(binaryFrame(data));
    });
    term.onResize(({ cols, rows }) => {
      this.scheduleResize(cols, rows);
    });
    term.onSelectionChange(() => {
      if (this.prefs.copyOnSelect && term.hasSelection()) {
        void ipc.clipboard.writeText(term.getSelection());
      }
    });
    term.attachCustomKeyEventHandler((event) => this.onKey(event));
    this.term = term;
    return term;
  }

  /** Shows the terminal in host. */
  mount(host: HTMLElement): void {
    const element = this.container();
    host.appendChild(element);
    const term = this.terminal();
    if (!this.opened) {
      term.open(element);
      this.opened = true;
    }
    this.setVisible(true);
  }

  /** Removes the terminal from the page; the shell keeps running. */
  unmount(): void {
    this.setVisible(false);
    this.element?.remove();
  }

  /** WebGL rendering only while the terminal can be seen. */
  setVisible(visible: boolean): void {
    this.visible = visible;
    if (!visible) {
      this.webgl?.dispose();
      this.webgl = null;
      return;
    }
    if (this.term && this.opened && !this.webgl) {
      try {
        const webgl = new WebglAddon();
        webgl.onContextLoss(() => {
          // Back to the default renderer.
          webgl.dispose();
          if (this.webgl === webgl) this.webgl = null;
        });
        this.term.loadAddon(webgl);
        this.webgl = webgl;
      } catch {
        this.webgl = null;
      }
    }
    this.fit();
  }

  /** Adapts the number of columns and rows to the size of the panel. */
  fit(): void {
    if (!this.visible || !this.opened) return;
    try {
      this.fitAddon?.fit();
    } catch {
      // Not laid out yet.
    }
  }

  focus(): void {
    this.term?.focus();
  }

  applyPreferences(prefs: TerminalPreferences): void {
    this.prefs = prefs;
    if (this.term) {
      this.term.options = terminalOptions(prefs);
      this.fit();
    }
  }

  /** Follows the colours of the interface theme. */
  applyTheme(): void {
    if (this.term) this.term.options.theme = terminalTheme();
  }

  private set(state: Partial<TerminalState>): void {
    useTerminal.setState(state);
  }

  /** Opens a terminal running shellId, closing the current one. */
  async start(shellId: string): Promise<void> {
    const previous = useTerminal.getState().session;
    this.disconnect();
    if (previous) await ipc.terminal.close(previous.id).catch(() => undefined);
    this.set({ status: "starting", session: null, exitCode: null, error: null });
    const term = this.terminal();
    term.reset();
    try {
      const session = await ipc.terminal.start(shellId, term.cols, term.rows);
      this.connect(session);
    } catch (error) {
      this.set({ status: "failed", error });
    }
  }

  /** Attaches to the terminal left open (page reloaded). */
  async restore(): Promise<boolean> {
    const sessions = await ipc.terminal.sessions().catch(() => []);
    const last = sessions.at(-1);
    if (!last) return false;
    this.connect(last);
    return true;
  }

  private connect(session: TerminalSession): void {
    this.disconnect();
    this.set({
      session,
      status: session.exited ? "exited" : "running",
      exitCode: session.exited ? session.exitCode : null,
    });
    const socket = ipc.terminal.connect();
    socket.binaryType = "arraybuffer";
    socket.onopen = () => {
      socket.send(openFrame(session.id));
    };
    socket.onmessage = (event: MessageEvent) => {
      if (event.data instanceof ArrayBuffer) this.receive(event.data);
    };
    socket.onclose = () => {
      if (this.socket !== socket) return;
      this.socket = null;
      if (useTerminal.getState().status === "running") this.set({ status: "lost" });
    };
    this.socket = socket;
  }

  private disconnect(): void {
    const socket = this.socket;
    this.socket = null;
    clearTimeout(this.ackTimer);
    this.unacked = 0;
    socket?.close();
  }

  private receive(data: ArrayBuffer): void {
    const frame = parseFrame(data);
    if (!frame) return;
    switch (frame.kind) {
      case "data": {
        const size = frame.bytes.length;
        this.terminal().write(frame.bytes, () => {
          this.ack(size);
        });
        break;
      }
      case "exit":
        this.set({ status: "exited", exitCode: frame.code });
        break;
      case "gone":
        this.set({ status: "lost" });
        break;
    }
  }

  private send(frame: Uint8Array): void {
    if (this.socket?.readyState === OPEN && useTerminal.getState().status === "running") {
      this.socket.send(frame);
    }
  }

  private ack(bytes: number): void {
    this.unacked += bytes;
    clearTimeout(this.ackTimer);
    if (this.unacked >= ACK_THRESHOLD) {
      this.flushAck();
    } else {
      this.ackTimer = setTimeout(() => {
        this.flushAck();
      }, ACK_DELAY_MS);
    }
  }

  private flushAck(): void {
    if (this.unacked > 0 && this.socket?.readyState === OPEN) {
      this.socket.send(ackFrame(this.unacked));
    }
    this.unacked = 0;
  }

  private scheduleResize(cols: number, rows: number): void {
    clearTimeout(this.resizeTimer);
    this.resizeTimer = setTimeout(() => {
      const { session, status } = useTerminal.getState();
      if (session && status === "running") {
        void ipc.terminal.resize(session.id, cols, rows).catch(() => undefined);
      }
    }, RESIZE_DELAY_MS);
  }

  /** Copies the selection; returns false without one. */
  copy(): boolean {
    const term = this.term;
    if (!term?.hasSelection()) return false;
    void ipc.clipboard.writeText(term.getSelection());
    term.clearSelection();
    return true;
  }

  async pasteFromClipboard(): Promise<void> {
    const text = await ipc.clipboard.readText().catch(() => "");
    this.paste(text);
  }

  /** Pastes text; several lines wait for confirmation when the option is on. */
  paste(text: string): void {
    if (text === "") return;
    if (this.prefs.warnMultilinePaste && /[\r\n]/.test(text.replace(/[\r\n]+$/, ""))) {
      this.set({ pendingPaste: text });
      return;
    }
    this.term?.paste(text);
  }

  confirmPaste(): void {
    const text = useTerminal.getState().pendingPaste;
    this.set({ pendingPaste: null });
    if (text) this.term?.paste(text);
    this.focus();
  }

  cancelPaste(): void {
    this.set({ pendingPaste: null });
    this.focus();
  }

  private onKey(event: KeyboardEvent): boolean {
    // Reserved shortcuts (palette, help, panel) reach the application.
    if (shortcuts.isReservedInTerminal(event)) return false;
    if (event.type !== "keydown" || !event.ctrlKey || !event.shiftKey || event.altKey) return true;
    if (event.code === "KeyC") {
      this.copy();
      return false;
    }
    if (event.code === "KeyV") {
      void this.pasteFromClipboard();
      return false;
    }
    return true;
  }

  private onContextMenu(event: MouseEvent): void {
    if (this.prefs.rightClick === "none") return;
    event.preventDefault();
    if (this.prefs.rightClick === "copyPaste" && this.copy()) return;
    void this.pasteFromClipboard();
  }

  /** Forgets everything (tests). */
  reset(): void {
    this.disconnect();
    this.webgl?.dispose();
    this.term?.dispose();
    this.element?.remove();
    this.term = null;
    this.fitAddon = null;
    this.webgl = null;
    this.element = null;
    this.opened = false;
    this.visible = false;
    this.prefs = DEFAULT_PREFERENCES;
    useTerminal.setState({
      status: "idle",
      session: null,
      exitCode: null,
      error: null,
      pendingPaste: null,
    });
  }
}

export const terminalController = new TerminalController();
