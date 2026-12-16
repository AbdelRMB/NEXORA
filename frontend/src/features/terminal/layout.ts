/**
 * The splits of a terminal tab: a binary tree whose leaves are terminals.
 * Pure functions: the store keeps the tree and replaces it on every change.
 */

export type Direction = "row" | "column";

export type Pane =
  | { kind: "leaf"; id: string; sessionId: string }
  | { kind: "split"; id: string; direction: Direction; ratio: number; children: [Pane, Pane] };

let counter = 0;
/** A pane identifier, unique in the page. */
export function paneId(): string {
  counter += 1;
  return `pane-${String(Date.now())}-${String(counter)}`;
}

export function leaf(sessionId: string, id = paneId()): Pane {
  return { kind: "leaf", id, sessionId };
}

/** The terminals of a tree, left to right, top to bottom. */
export function sessionsOf(pane: Pane): string[] {
  return pane.kind === "leaf"
    ? [pane.sessionId]
    : [...sessionsOf(pane.children[0]), ...sessionsOf(pane.children[1])];
}

export function leaves(pane: Pane): Extract<Pane, { kind: "leaf" }>[] {
  return pane.kind === "leaf" ? [pane] : [...leaves(pane.children[0]), ...leaves(pane.children[1])];
}

export function findLeaf(pane: Pane, id: string): Extract<Pane, { kind: "leaf" }> | null {
  return leaves(pane).find((l) => l.id === id) ?? null;
}

/** Splits the pane id: the new terminal goes after it (right or below). */
export function split(
  pane: Pane,
  id: string,
  direction: Direction,
  sessionId: string,
): { root: Pane; created: string } {
  const created = paneId();
  const walk = (p: Pane): Pane => {
    if (p.kind === "leaf") {
      if (p.id !== id) return p;
      return {
        kind: "split",
        id: paneId(),
        direction,
        ratio: 0.5,
        children: [p, leaf(sessionId, created)],
      };
    }
    return { ...p, children: [walk(p.children[0]), walk(p.children[1])] };
  };
  return { root: walk(pane), created };
}

/** Removes the pane id; its sibling takes the room. Null when the tree is empty. */
export function remove(pane: Pane, id: string): Pane | null {
  if (pane.kind === "leaf") return pane.id === id ? null : pane;
  const [a, b] = pane.children;
  const left = remove(a, id);
  const right = remove(b, id);
  if (!left) return right;
  if (!right) return left;
  return { ...pane, children: [left, right] };
}

/** Removes the leaves of a terminal. */
export function removeSession(pane: Pane, sessionId: string): Pane | null {
  let current: Pane | null = pane;
  for (const l of leaves(pane)) {
    if (l.sessionId === sessionId && current) current = remove(current, l.id);
  }
  return current;
}

/** Replaces the terminal of a leaf (restoration gives new identifiers). */
export function mapSessions(pane: Pane, map: (sessionId: string) => string | null): Pane | null {
  if (pane.kind === "leaf") {
    const next = map(pane.sessionId);
    return next === null ? null : { ...pane, sessionId: next };
  }
  const a = mapSessions(pane.children[0], map);
  const b = mapSessions(pane.children[1], map);
  if (!a) return b;
  if (!b) return a;
  return { ...pane, children: [a, b] };
}

export function setRatio(pane: Pane, id: string, ratio: number): Pane {
  if (pane.kind === "leaf") return pane;
  if (pane.id === id) return { ...pane, ratio: Math.min(0.9, Math.max(0.1, ratio)) };
  return {
    ...pane,
    children: [setRatio(pane.children[0], id, ratio), setRatio(pane.children[1], id, ratio)],
  };
}

/** Bounding boxes of the leaves, in a unit square (keyboard navigation). */
function boxes(
  pane: Pane,
  x = 0,
  y = 0,
  w = 1,
  h = 1,
  out: { id: string; x: number; y: number; w: number; h: number }[] = [],
) {
  if (pane.kind === "leaf") {
    out.push({ id: pane.id, x, y, w, h });
    return out;
  }
  const r = pane.ratio;
  if (pane.direction === "row") {
    boxes(pane.children[0], x, y, w * r, h, out);
    boxes(pane.children[1], x + w * r, y, w * (1 - r), h, out);
  } else {
    boxes(pane.children[0], x, y, w, h * r, out);
    boxes(pane.children[1], x, y + h * r, w, h * (1 - r), out);
  }
  return out;
}

export type Move = "left" | "right" | "up" | "down";

/** The neighbour of a pane in a direction (Alt+arrows), or null. */
export function neighbour(pane: Pane, id: string, move: Move): string | null {
  const all = boxes(pane);
  const from = all.find((b) => b.id === id);
  if (!from) return null;
  const cx = from.x + from.w / 2;
  const cy = from.y + from.h / 2;
  const eps = 1e-9;
  const candidates = all.filter((b) => {
    if (b.id === id) return false;
    switch (move) {
      case "left":
        return b.x + b.w <= from.x + eps && b.y < from.y + from.h && b.y + b.h > from.y;
      case "right":
        return b.x >= from.x + from.w - eps && b.y < from.y + from.h && b.y + b.h > from.y;
      case "up":
        return b.y + b.h <= from.y + eps && b.x < from.x + from.w && b.x + b.w > from.x;
      case "down":
        return b.y >= from.y + from.h - eps && b.x < from.x + from.w && b.x + b.w > from.x;
    }
  });
  candidates.sort(
    (a, b) =>
      Math.hypot(a.x + a.w / 2 - cx, a.y + a.h / 2 - cy) -
      Math.hypot(b.x + b.w / 2 - cx, b.y + b.h / 2 - cy),
  );
  return candidates[0]?.id ?? null;
}
