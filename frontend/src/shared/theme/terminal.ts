const ANSI_NAMES = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"] as const;

export interface TerminalTheme {
  background: string;
  foreground: string;
  cursor: string;
  selectionBackground: string;
  ansi: string[];
}

/**
 * Builds the terminal colours (xterm.js format) from the tokens of the active
 * theme, so the terminal always matches the interface.
 */
export function terminalTheme(root: Element = document.documentElement): TerminalTheme {
  const style = getComputedStyle(root);
  const token = (name: string) => style.getPropertyValue(`--nx-${name}`).trim();
  return {
    background: token("bg"),
    foreground: token("text"),
    cursor: token("accent"),
    selectionBackground: token("border-strong"),
    ansi: [
      ...ANSI_NAMES.map((name) => token(`ansi-${name}`)),
      ...ANSI_NAMES.map((name) => token(`ansi-bright-${name}`)),
    ],
  };
}
