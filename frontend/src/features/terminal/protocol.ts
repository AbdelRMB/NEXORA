// Frames of the "terminal" stream (internal/terminal/session.go). Each
// frame starts with a kind byte.

const code = (kind: string) => kind.charCodeAt(0);

export const FRAME = {
  // Go → frontend.
  data: code("d"),
  exit: code("x"),
  gone: code("g"),
  // Frontend → Go.
  open: code("o"),
  openReplay: code("r"),
  input: code("i"),
  ack: code("a"),
} as const;

const encoder = new TextEncoder();

function frame(kind: number, body: Uint8Array): Uint8Array {
  const out = new Uint8Array(body.length + 1);
  out[0] = kind;
  out.set(body, 1);
  return out;
}

/** First frame of a connection: the session to display. */
export function openFrame(sessionId: string): Uint8Array {
  return frame(FRAME.open, encoder.encode(sessionId));
}

/** Opens a connection and first receives the output kept by the session (new view). */
export function openReplayFrame(sessionId: string): Uint8Array {
  return frame(FRAME.openReplay, encoder.encode(sessionId));
}

/** Keyboard input typed in xterm.js (UTF-8). */
export function inputFrame(text: string): Uint8Array {
  return frame(FRAME.input, encoder.encode(text));
}

/** Raw input bytes (xterm.js onBinary: one character per byte). */
export function binaryFrame(data: string): Uint8Array {
  return frame(
    FRAME.input,
    Uint8Array.from(data, (c) => c.charCodeAt(0) & 0xff),
  );
}

/** Acknowledges output bytes that xterm.js has displayed. */
export function ackFrame(bytes: number): Uint8Array {
  const out = new Uint8Array(5);
  out[0] = FRAME.ack;
  new DataView(out.buffer).setUint32(1, bytes, true);
  return out;
}

export type IncomingFrame =
  { kind: "data"; bytes: Uint8Array } | { kind: "exit"; code: number } | { kind: "gone" };

/** Reads a frame from Go; unknown frames give null. */
export function parseFrame(data: ArrayBuffer): IncomingFrame | null {
  const bytes = new Uint8Array(data);
  switch (bytes[0]) {
    case FRAME.data:
      return { kind: "data", bytes: bytes.subarray(1) };
    case FRAME.exit:
      return bytes.length === 5
        ? { kind: "exit", code: new DataView(data).getInt32(1, true) }
        : null;
    case FRAME.gone:
      return { kind: "gone" };
    default:
      return null;
  }
}
