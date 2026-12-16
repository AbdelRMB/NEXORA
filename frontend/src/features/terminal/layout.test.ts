import { describe, expect, it } from "vitest";

import {
  leaf,
  leaves,
  mapSessions,
  neighbour,
  remove,
  removeSession,
  sessionsOf,
  split,
} from "./layout";

describe("terminal layout", () => {
  it("splits, navigates and removes panes", () => {
    const root = leaf("a", "p1");
    const right = split(root, "p1", "row", "b");
    const below = split(right.root, right.created, "column", "c");
    expect(sessionsOf(below.root)).toEqual(["a", "b", "c"]);
    expect(neighbour(below.root, "p1", "right")).toBe(right.created);
    expect(neighbour(below.root, right.created, "down")).toBe(below.created);
    expect(neighbour(below.root, below.created, "left")).toBe("p1");
    expect(neighbour(below.root, "p1", "left")).toBeNull();

    const without = remove(below.root, right.created);
    expect(without && sessionsOf(without)).toEqual(["a", "c"]);
    expect(remove(leaf("x", "only"), "only")).toBeNull();
    const noB = removeSession(below.root, "b");
    expect(noB && leaves(noB).map((l) => l.sessionId)).toEqual(["a", "c"]);
  });

  it("maps the terminals of a restored tree", () => {
    const tree = split(leaf("old1", "p1"), "p1", "row", "old2").root;
    const mapped = mapSessions(tree, (id) => (id === "old1" ? "new1" : null));
    expect(mapped && sessionsOf(mapped)).toEqual(["new1"]);
  });
});
