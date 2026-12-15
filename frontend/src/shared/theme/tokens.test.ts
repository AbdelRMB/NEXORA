import { readFileSync } from "node:fs";
import { join } from "node:path";

import { describe, expect, it } from "vitest";

import { ACCENT_PRESETS, makeAccent, resolveTheme } from "@/shared/theme/appearance";
import { contrastRatio, readableForeground } from "@/shared/theme/color";

// Read from disk: Vitest does not load CSS files (tests run from frontend/).
const css = readFileSync(join(process.cwd(), "src", "shared", "styles", "tokens.css"), "utf8");

/** Reads the hex tokens declared in the block that starts with `selector`. */
function palette(selector: string): Record<string, string> {
  const start = css.indexOf(selector);
  const block = css.slice(start, css.indexOf("}", start));
  return Object.fromEntries(
    [...block.matchAll(/--nx-([a-z0-9-]+):\s*(#[0-9a-f]{6})/gi)].map((m) => [m[1], m[2]]),
  ) as Record<string, string>;
}

const themes = {
  dark: palette('[data-theme="dark"] {'),
  light: palette('[data-theme="light"] {'),
};

// WCAG AA: 4.5:1 for body text. Faint text and status colours are used for
// secondary information and icons: 3:1 (AA large text / UI components).
const PAIRS: [string, string, number][] = [
  ["text", "bg", 4.5],
  ["text", "bg-elevated", 4.5],
  ["text", "surface", 4.5],
  ["text-muted", "bg", 4.5],
  ["text-muted", "bg-subtle", 4.5],
  ["text-faint", "bg", 3],
  ["text-faint", "bg-subtle", 3],
  ["success", "bg", 3],
  ["warning", "bg", 3],
  ["danger", "bg", 3],
  ["info", "bg", 3],
  ["git-added", "bg", 3],
  ["git-modified", "bg", 3],
  ["git-deleted", "bg", 3],
  ["git-renamed", "bg", 3],
  ["git-untracked", "bg", 3],
  ["git-conflict", "bg", 3],
];

describe.each(Object.entries(themes))("%s theme", (_, tokens) => {
  it("defines the same tokens as the other theme", () => {
    expect(Object.keys(tokens).sort()).toEqual(Object.keys(themes.dark).sort());
  });

  it.each(PAIRS)("%s on %s reaches %s:1", (fg, bg, min) => {
    const ratio = contrastRatio(tokens[fg] ?? "", tokens[bg] ?? "");
    expect(ratio).toBeGreaterThanOrEqual(min);
  });

  it("has 16 ANSI colours", () => {
    expect(Object.keys(tokens).filter((key) => key.startsWith("ansi-"))).toHaveLength(16);
  });
});

describe("accents", () => {
  it.each(ACCENT_PRESETS)("$id keeps its text readable (AA)", ({ id, color }) => {
    const accent = makeAccent(id, color);
    expect(contrastRatio(accent.color, accent.fg)).toBeGreaterThanOrEqual(4.5);
  });

  it("picks black text on a light custom accent", () => {
    expect(readableForeground("#ffd60a")).toBe("#000000");
    expect(makeAccent("custom", "#FFD60A")).toEqual({
      id: "custom",
      color: "#ffd60a",
      fg: "#000000",
    });
  });

  it("rejects invalid colours", () => {
    expect(() => makeAccent("custom", "red")).toThrow();
  });
});

describe("resolveTheme", () => {
  it("follows the system only in system mode", () => {
    expect(resolveTheme("system", true)).toBe("light");
    expect(resolveTheme("system", false)).toBe("dark");
    expect(resolveTheme("dark", true)).toBe("dark");
  });
});
