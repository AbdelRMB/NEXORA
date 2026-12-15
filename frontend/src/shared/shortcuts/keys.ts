/**
 * Keyboard combinations are written like "Mod+Shift+K"; a chord is several
 * combinations separated by a space ("Mod+K Mod+S"). "Mod" is Ctrl on
 * Windows and Linux and Cmd on macOS.
 */

const MODIFIERS = ["ctrl", "alt", "shift", "meta"] as const;
type Modifier = (typeof MODIFIERS)[number];

export const isMac = () =>
  typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform);

const KEY_ALIASES: Record<string, string> = {
  esc: "escape",
  return: "enter",
  space: " ",
  plus: "+",
  up: "arrowup",
  down: "arrowdown",
  left: "arrowleft",
  right: "arrowright",
  del: "delete",
};

/** Normalises one combination: "Mod+Shift+k" -> "ctrl+shift+k". */
export function normalizeCombo(combo: string, mac = isMac()): string {
  const parts = combo
    .split("+")
    .map((p) => p.trim().toLowerCase())
    .filter(Boolean);
  const mods = new Set<Modifier>();
  let key = "";
  for (const part of parts) {
    const mod = part === "mod" ? (mac ? "meta" : "ctrl") : part === "cmd" ? "meta" : part;
    if ((MODIFIERS as readonly string[]).includes(mod)) {
      mods.add(mod as Modifier);
    } else {
      key = KEY_ALIASES[part] ?? part;
    }
  }
  if (!key) {
    throw new Error(`Shortcut "${combo}" has no key`);
  }
  return [...MODIFIERS.filter((m) => mods.has(m)), key].join("+");
}

/** Normalises a whole sequence: "Mod+K Mod+S" -> ["ctrl+k", "ctrl+s"]. */
export function parseSequence(sequence: string, mac = isMac()): string[] {
  return sequence
    .trim()
    .split(/\s+/)
    .map((combo) => normalizeCombo(combo, mac));
}

/** Converts a keyboard event to a normalised combination. */
export function eventToCombo(
  event: Pick<KeyboardEvent, "key" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey" | "code">,
): string | null {
  let key = event.key.toLowerCase();
  if (["control", "alt", "shift", "meta", "os"].includes(key)) {
    return null;
  }
  // Use the physical key for letters and digits so that layouts (AZERTY…)
  // and Shift do not change the combination.
  if (/^Key[A-Z]$/.test(event.code)) {
    key = event.code.slice(3).toLowerCase();
  } else if (/^Digit[0-9]$/.test(event.code)) {
    key = event.code.slice(5);
  }
  const mods: Modifier[] = [];
  if (event.ctrlKey) mods.push("ctrl");
  if (event.altKey) mods.push("alt");
  if (event.shiftKey) mods.push("shift");
  if (event.metaKey) mods.push("meta");
  return [...mods, key].join("+");
}

/** Normalised key names of a sequence: [["ctrl", "k"], ["ctrl", "s"]]. */
export function displaySequence(sequence: string, mac = isMac()): string[][] {
  return parseSequence(sequence, mac).map((combo) => combo.split("+"));
}
