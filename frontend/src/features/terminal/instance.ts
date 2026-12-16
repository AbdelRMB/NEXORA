import "@xterm/xterm/css/xterm.css";

import { FitAddon } from "@xterm/addon-fit";
import { type ISearchOptions, SearchAddon } from "@xterm/addon-search";
import { SerializeAddon } from "@xterm/addon-serialize";
import { Unicode11Addon } from "@xterm/addon-unicode11";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { WebglAddon } from "@xterm/addon-webgl";
import { type ILink, type ITerminalOptions, Terminal } from "@xterm/xterm";

import { ipc, type SettingValues, type StreamSocket } from "@/shared/lib/ipc";
import { shortcuts } from "@/shared/shortcuts";
import { terminalTheme } from "@/shared/theme/terminal";

import { findPaths } from "./paths";
import {
  ackFrame,
  binaryFrame,
  inputFrame,
  openFrame,
  openReplayFrame,
  parseFrame,
} from "./protocol";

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

/** What an instance tells the store. */
export interface InstanceEvents {
  exit: (code: number) => void;
  lost: () => void;
  /** Output arrived (unread when the terminal is hidden). */
  output: () => void;
  /** Several lines wait for a confirmation before being pasted. */
  confirmPaste: (text: string) => void;
  error: (error: unknown) => void;
}

/** Output bytes acknowledged at once, or after ACK_DELAY_MS. */
/**
 * Latency measurement, off unless sessionStorage holds
 * "nexora.terminalMetrics" = "1" (set through the WebView2 debugging
 * port when measuring, see docs/TERMINAL.md). It records, for the terminal
 * opened last, the time between a key sent to the shell and the next output
 * written on screen, for the last MAX_SAMPLES keys. It reads nothing and
 * changes nothing.
 */
export interface TerminalMetrics {
  latencies: number[];
  /** Output frames and bytes received, first and last arrival (ms). */
  frames: number;
  bytes: number;
  firstAt: number;
  lastAt: number;
  /** Longest wait between a frame received and written on screen (ms). */
  maxWriteLag: number;
}

const MAX_SAMPLES = 1000;

function metricsEnabled(): boolean {
  try {
    return sessionStorage.getItem("nexora.terminalMetrics") === "1";
  } catch {
    return false;
  }
}

const ACK_THRESHOLD = 32 * 1024;
const ACK_DELAY_MS = 100;
/** The backend is told the new size once resizing stops. */
const RESIZE_DELAY_MS = 100;
const OPEN = 1;
/** Screen kept when the terminals are saved (lines of scrollback). */
const SERIALIZE_LINES = 2000;

/** Shared preferences of every terminal. */
let preferences: TerminalPreferences = DEFAULT_PREFERENCES;

/**
 * One terminal: the xterm.js instance and its stream connection. It lives
 * outside the components: closing a view keeps the shell and its output.
 */
export class TerminalInstance {
  private term: Terminal;
  private fitAddon = new FitAddon();
  private searchAddon = new SearchAddon();
  private serializeAddon = new SerializeAddon();
  private webgl: WebglAddon | null = null;
  readonly element: HTMLDivElement;
  private opened = false;
  private visible = false;
  private socket: StreamSocket | null = null;
  private unacked = 0;
  private ackTimer: ReturnType<typeof setTimeout> | undefined;
  private resizeTimer: ReturnType<typeof setTimeout> | undefined;
  private running = true;
  private metrics: TerminalMetrics | null = null;
  private keySentAt: number | null = null;

  constructor(
    readonly sessionId: string,
    private readonly events: InstanceEvents,
  ) {
    this.element = document.createElement("div");
    this.element.className = "h-full w-full";
    this.element.addEventListener("contextmenu", (event) => {
      this.onContextMenu(event);
    });
    this.element.addEventListener(
      "paste",
      (event) => {
        event.preventDefault();
        event.stopPropagation();
        this.paste(event.clipboardData?.getData("text/plain") ?? "");
      },
      true,
    );
    const term = new Terminal({
      allowProposedApi: true,
      scrollback: 5000,
      theme: terminalTheme(),
      ...terminalOptions(preferences),
    });
    term.loadAddon(this.fitAddon);
    term.loadAddon(new Unicode11Addon());
    term.unicode.activeVersion = "11";
    term.loadAddon(this.searchAddon);
    term.loadAddon(this.serializeAddon);
    term.loadAddon(
      new WebLinksAddon((_event, uri) => {
        void ipc.browser.openURL(uri);
      }),
    );
    term.registerLinkProvider({
      provideLinks: (y, callback) => {
        callback(this.pathLinks(y));
      },
    });
    if (metricsEnabled()) {
      this.metrics = { latencies: [], frames: 0, bytes: 0, firstAt: 0, lastAt: 0, maxWriteLag: 0 };
      Object.assign(window, { __nexoraTerminalMetrics: this.metrics });
    }
    term.onData((data) => {
      if (this.metrics && this.keySentAt === null) this.keySentAt = performance.now();
      this.send(inputFrame(data));
    });
    term.onBinary((data) => {
      this.send(binaryFrame(data));
    });
    term.onResize(({ cols, rows }) => {
      this.scheduleResize(cols, rows);
    });
    term.onSelectionChange(() => {
      if (preferences.copyOnSelect && term.hasSelection())
        void ipc.clipboard.writeText(term.getSelection());
    });
    term.attachCustomKeyEventHandler((event) => this.onKey(event));
    this.term = term;
  }

  static setPreferences(p: TerminalPreferences, all: Iterable<TerminalInstance>): void {
    preferences = p;
    for (const i of all) {
      i.term.options = terminalOptions(p);
      i.fit();
    }
  }

  static resetPreferences(): void {
    preferences = DEFAULT_PREFERENCES;
  }

  get cols(): number {
    return this.term.cols;
  }

  get rows(): number {
    return this.term.rows;
  }

  /** Shows the terminal in host (a pane). */
  mount(host: HTMLElement): void {
    host.appendChild(this.element);
    if (!this.opened) {
      this.term.open(this.element);
      this.opened = true;
    }
    this.setVisible(true);
  }

  /** Takes the terminal off the page; the shell keeps running. */
  unmount(): void {
    this.setVisible(false);
    this.element.remove();
  }

  /** WebGL rendering only while the terminal can be seen. */
  setVisible(visible: boolean): void {
    this.visible = visible;
    if (!visible) {
      this.webgl?.dispose();
      this.webgl = null;
      return;
    }
    if (this.opened && !this.webgl) {
      try {
        const webgl = new WebglAddon();
        webgl.onContextLoss(() => {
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

  isVisible(): boolean {
    return this.visible;
  }

  fit(): void {
    if (!this.visible || !this.opened) return;
    try {
      this.fitAddon.fit();
    } catch {
      // Not laid out yet.
    }
  }

  focus(): void {
    this.term.focus();
  }

  applyTheme(): void {
    this.term.options.theme = terminalTheme();
  }

  /** Writes text before the output (screen of a restored session). */
  writeRestored(content: string, marker: string): void {
    this.term.write(content);
    this.term.write(`\r\n\x1b[2m── ${marker} ──\x1b[0m\r\n`);
  }

  /** The screen and recent scrollback, as VT sequences. */
  serialize(): string {
    try {
      return this.serializeAddon.serialize({ scrollback: SERIALIZE_LINES });
    } catch {
      return "";
    }
  }

  find(
    text: string,
    options: { caseSensitive: boolean; regex: boolean },
    previous = false,
  ): boolean {
    const o: ISearchOptions = {
      caseSensitive: options.caseSensitive,
      regex: options.regex,
      incremental: !previous,
    };
    try {
      return previous ? this.searchAddon.findPrevious(text, o) : this.searchAddon.findNext(text, o);
    } catch {
      return false; // invalid regular expression
    }
  }

  clearSearch(): void {
    this.searchAddon.clearDecorations();
    this.term.clearSelection();
  }

  /** Connects to the session; replay redraws its kept output (new view). */
  connect(replay: boolean): void {
    this.disconnect();
    this.running = true;
    const socket = ipc.terminal.connect();
    socket.binaryType = "arraybuffer";
    socket.onopen = () => {
      socket.send(replay ? openReplayFrame(this.sessionId) : openFrame(this.sessionId));
    };
    socket.onmessage = (event: MessageEvent) => {
      if (event.data instanceof ArrayBuffer) this.receive(event.data);
    };
    socket.onclose = () => {
      if (this.socket !== socket) return;
      this.socket = null;
      if (this.running) this.events.lost();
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
        const receivedAt = this.recordFrame(size);
        this.term.write(frame.bytes, () => {
          this.recordLatency(receivedAt);
          this.ack(size);
        });
        this.events.output();
        break;
      }
      case "exit":
        this.running = false;
        this.events.exit(frame.code);
        break;
      case "gone":
        this.running = false;
        this.events.lost();
        break;
    }
  }

  private send(frame: Uint8Array): void {
    if (this.socket?.readyState === OPEN && this.running) this.socket.send(frame);
  }

  /** Types text in the shell (a command run in the active terminal). */
  type(text: string): void {
    this.send(inputFrame(text));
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
    if (this.unacked > 0 && this.socket?.readyState === OPEN)
      this.socket.send(ackFrame(this.unacked));
    this.unacked = 0;
  }

  private scheduleResize(cols: number, rows: number): void {
    clearTimeout(this.resizeTimer);
    this.resizeTimer = setTimeout(() => {
      if (this.running) void ipc.terminal.resize(this.sessionId, cols, rows).catch(() => undefined);
    }, RESIZE_DELAY_MS);
  }

  private pathLinks(y: number): ILink[] | undefined {
    const text = this.term.buffer.active.getLine(y - 1)?.translateToString(true) ?? "";
    const links = findPaths(text).map((match): ILink => ({
      text: text.slice(match.start, match.end),
      range: { start: { x: match.start + 1, y }, end: { x: match.end, y } },
      decorations: { underline: true, pointerCursor: true },
      activate: () => {
        ipc.terminal
          .openPath(this.sessionId, match.path, match.line, match.column)
          .catch((error: unknown) => {
            this.events.error(error);
          });
      },
    }));
    return links.length > 0 ? links : undefined;
  }

  copy(): boolean {
    if (!this.term.hasSelection()) return false;
    void ipc.clipboard.writeText(this.term.getSelection());
    this.term.clearSelection();
    return true;
  }

  async pasteFromClipboard(): Promise<void> {
    const text = await ipc.clipboard.readText().catch(() => "");
    this.paste(text);
  }

  /** Pastes text; several lines wait for confirmation when the option is on. */
  paste(text: string): void {
    if (text === "") return;
    if (preferences.warnMultilinePaste && /[\r\n]/.test(text.replace(/[\r\n]+$/, ""))) {
      this.events.confirmPaste(text);
      return;
    }
    this.term.paste(text);
  }

  /** Pastes text already confirmed. */
  pasteConfirmed(text: string): void {
    this.term.paste(text);
    this.focus();
  }

  private onKey(event: KeyboardEvent): boolean {
    // Reserved and terminal shortcuts (palette, tabs, panes) reach the application.
    if (shortcuts.isReservedInTerminal(event) || shortcuts.isTerminalShortcut(event)) return false;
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
    if (preferences.rightClick === "none") return;
    event.preventDefault();
    if (preferences.rightClick === "copyPaste" && this.copy()) return;
    void this.pasteFromClipboard();
  }

  private recordFrame(size: number): number {
    const m = this.metrics;
    if (!m) return 0;
    const now = performance.now();
    if (m.frames === 0) m.firstAt = now;
    m.frames += 1;
    m.bytes += size;
    m.lastAt = now;
    return now;
  }

  private recordLatency(receivedAt: number): void {
    if (this.metrics && receivedAt > 0) {
      this.metrics.maxWriteLag = Math.max(this.metrics.maxWriteLag, performance.now() - receivedAt);
    }
    if (!this.metrics || this.keySentAt === null) return;
    const latencies = this.metrics.latencies;
    latencies.push(performance.now() - this.keySentAt);
    if (latencies.length > MAX_SAMPLES) latencies.shift();
    this.keySentAt = null;
  }

  /** Types as the keyboard would (tests and latency measurement). */
  input(data: string): void {
    this.term.input(data);
  }

  dispose(): void {
    this.metrics = null;
    this.running = false;
    this.disconnect();
    this.webgl?.dispose();
    this.term.dispose();
    this.element.remove();
  }
}
