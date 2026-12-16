import { afterEach, describe, expect, it, vi } from "vitest";

import { displaySequence, normalizeCombo, parseSequence } from "@/shared/shortcuts/keys";
import { ShortcutRegistry } from "@/shared/shortcuts/registry";

function key(code: string, mods: Partial<KeyboardEvent> = {}): KeyboardEvent {
  const letter = code.startsWith("Key") ? code.slice(3).toLowerCase() : code;
  return new KeyboardEvent("keydown", { key: letter, code, ...mods });
}

afterEach(() => {
  vi.useRealTimers();
});

describe("keys", () => {
  it("normalises modifiers in a fixed order", () => {
    expect(normalizeCombo("Shift+Mod+k", false)).toBe("ctrl+shift+k");
    expect(normalizeCombo("Mod+K", true)).toBe("meta+k");
    expect(parseSequence("Mod+K  Mod+S", false)).toEqual(["ctrl+k", "ctrl+s"]);
  });

  it("formats sequences for display", () => {
    expect(displaySequence("Mod+Shift+P", false)).toEqual([["ctrl", "shift", "p"]]);
    expect(displaySequence("Esc", false)).toEqual([["escape"]]);
  });

  it("rejects a combination without key", () => {
    expect(() => normalizeCombo("Ctrl+Shift", false)).toThrow();
  });
});

describe("ShortcutRegistry", () => {
  it("runs a simple shortcut, whatever the keyboard layout", () => {
    const registry = new ShortcutRegistry(false);
    const run = vi.fn();
    registry.register({ id: "a", keys: "Mod+K", scope: "global", labelKey: "x", run });

    // AZERTY: the physical KeyK still reports code "KeyK".
    expect(registry.handle(key("KeyK", { ctrlKey: true }), ["global"])).toBe(true);
    expect(run).toHaveBeenCalledOnce();
    expect(registry.handle(key("KeyK"), ["global"])).toBe(false);
  });

  it("supports chords", () => {
    const registry = new ShortcutRegistry(false);
    const run = vi.fn();
    registry.register({ id: "c", keys: "Mod+K Mod+S", scope: "global", labelKey: "x", run });

    expect(registry.handle(key("KeyK", { ctrlKey: true }), ["global"])).toBe(true);
    expect(run).not.toHaveBeenCalled();
    expect(registry.pendingKeys()).toEqual(["ctrl+k"]);
    expect(registry.handle(key("KeyS", { ctrlKey: true }), ["global"])).toBe(true);
    expect(run).toHaveBeenCalledOnce();
  });

  it("runs the short shortcut after a timeout when a chord shares its prefix", () => {
    vi.useFakeTimers();
    const registry = new ShortcutRegistry(false);
    const short = vi.fn();
    const chord = vi.fn();
    registry.register({ id: "s", keys: "Mod+K", scope: "global", labelKey: "x", run: short });
    registry.register({ id: "c", keys: "Mod+K Mod+S", scope: "global", labelKey: "x", run: chord });

    registry.handle(key("KeyK", { ctrlKey: true }), ["global"]);
    vi.advanceTimersByTime(2000);
    expect(short).toHaveBeenCalledOnce();
    expect(chord).not.toHaveBeenCalled();
    expect(registry.conflicts()).toEqual([{ keys: "Mod+K", scope: "global", ids: ["s", "c"] }]);
  });

  it("prefers the most specific scope", () => {
    const registry = new ShortcutRegistry(false);
    const global = vi.fn();
    const view = vi.fn();
    registry.register({ id: "g", keys: "Mod+F", scope: "global", labelKey: "x", run: global });
    registry.register({ id: "v", keys: "Mod+F", scope: "view", labelKey: "x", run: view });

    registry.handle(key("KeyF", { ctrlKey: true }), ["global", "view"]);
    expect(view).toHaveBeenCalledOnce();
    expect(global).not.toHaveBeenCalled();
  });

  it("lets the terminal capture keys except reserved shortcuts", () => {
    const registry = new ShortcutRegistry(false);
    const palette = vi.fn();
    const other = vi.fn();
    registry.register({
      id: "palette.open",
      keys: "Mod+K",
      scope: "global",
      labelKey: "x",
      run: palette,
    });
    registry.register({
      id: "nav.tasks",
      keys: "Mod+T",
      scope: "global",
      labelKey: "x",
      run: other,
    });

    expect(registry.handle(key("KeyT", { ctrlKey: true }), ["global", "terminal"])).toBe(false);
    expect(registry.handle(key("KeyK", { ctrlKey: true }), ["global", "terminal"])).toBe(true);
    expect(palette).toHaveBeenCalledOnce();
    expect(other).not.toHaveBeenCalled();
    expect(registry.isReservedInTerminal(key("KeyK", { ctrlKey: true }))).toBe(true);
    expect(registry.isReservedInTerminal(key("KeyT", { ctrlKey: true }))).toBe(false);
    expect(registry.isReservedInTerminal(key("KeyK"))).toBe(false);
  });

  it("ignores plain keys typed in a text field", () => {
    const registry = new ShortcutRegistry(false);
    const run = vi.fn();
    registry.register({ id: "q", keys: "?", scope: "global", labelKey: "x", run });

    expect(registry.handle(new KeyboardEvent("keydown", { key: "?" }), ["global"], true)).toBe(
      false,
    );
    expect(run).not.toHaveBeenCalled();
  });

  it("unregisters", () => {
    const registry = new ShortcutRegistry(false);
    const off = registry.register({
      id: "a",
      keys: "Mod+K",
      scope: "global",
      labelKey: "x",
      run: vi.fn(),
    });
    off();
    expect(registry.list()).toHaveLength(0);
  });
});
