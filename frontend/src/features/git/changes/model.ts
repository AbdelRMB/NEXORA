import type { GitEntry } from "@/shared/lib/ipc";

export type Section = "conflicts" | "staged" | "changes" | "untracked";

export const SECTIONS: readonly Section[] = ["conflicts", "staged", "changes", "untracked"];

/** A changed file in one section; a file staged and changed again is in two. */
export interface ChangeItem {
  key: string;
  section: Section;
  entry: GitEntry;
  /** The letter shown: M, A, D, R, C, T, U (conflict) or ? (untracked). */
  letter: string;
}

/** The porcelain letter of a side ("." when unchanged). */
function letterOf(entry: GitEntry, section: Section): string {
  if (section === "conflicts") return "U";
  if (section === "untracked") return "?";
  const raw = section === "staged" ? entry.index : entry.worktree;
  return raw === "." || raw === "" ? "M" : raw;
}

/** Splits the changed files into sections, filtered by name. */
export function itemsOf(entries: readonly GitEntry[], filter: string): ChangeItem[] {
  const needle = filter.trim().toLowerCase();
  const items: ChangeItem[] = [];
  for (const entry of entries) {
    if (needle !== "" && !entry.path.toLowerCase().includes(needle)) continue;
    const sections: Section[] = [];
    if (entry.kind === "unmerged") sections.push("conflicts");
    else if (entry.kind === "untracked") sections.push("untracked");
    else {
      if (entry.staged) sections.push("staged");
      if (entry.unstaged) sections.push("changes");
    }
    for (const section of sections) {
      items.push({
        key: `${section}:${entry.path}`,
        section,
        entry,
        letter: letterOf(entry, section),
      });
    }
  }
  return items;
}

/** Tone of a letter. */
export function toneOf(letter: string): "success" | "warning" | "danger" | "info" | "neutral" {
  switch (letter) {
    case "A":
    case "?":
      return "success";
    case "D":
    case "U":
      return "danger";
    case "R":
    case "C":
      return "info";
    case "M":
    case "T":
      return "warning";
    default:
      return "neutral";
  }
}

/** "src/app/main.go" → ["src/app", "main.go"]. */
export function splitPath(path: string): [string, string] {
  const i = path.lastIndexOf("/");
  return i < 0 ? ["", path] : [path.slice(0, i), path.slice(i + 1)];
}
