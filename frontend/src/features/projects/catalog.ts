/**
 * The project list engine: fuzzy search, combinable filters, sorts and
 * groups, run in the page on the whole catalogue (a few thousand projects
 * at most: well under 100 ms).
 */
import type { ProjectSummary } from "@/shared/lib/ipc";

export type StatusView = "default" | "archived" | "hidden" | "missing" | "all";
export type GitFilter = "modified" | "ahead" | "behind" | "conflicts" | "clean";
export type SortKey = "name" | "opened" | "modified" | "discovered" | "language" | "git";
export type GroupKey = "none" | "language" | "tag" | "volume" | "parent" | "owner" | "status";

export interface Criteria {
  text: string;
  view: StatusView;
  favorites: boolean;
  /** Opened in the last RECENT_DAYS days. */
  recent: boolean;
  tags: string[]; // tag IDs: any of them
  languages: string[];
  technologies: string[];
  volumes: string[];
  github: "any" | "yes" | "no";
  git: GitFilter[]; // any of them
}

export interface Sort {
  key: SortKey;
  descending: boolean;
}

export const EMPTY_CRITERIA: Criteria = {
  text: "",
  view: "default",
  favorites: false,
  recent: false,
  tags: [],
  languages: [],
  technologies: [],
  volumes: [],
  github: "any",
  git: [],
};

export const RECENT_DAYS = 7;

/** Statuses shown by each view. "default" hides archived and hidden ones. */
const VIEW_STATUSES: Record<Exclude<StatusView, "all">, readonly string[]> = {
  default: ["active", "missing", "volume_unavailable"],
  archived: ["archived"],
  hidden: ["hidden"],
  missing: ["missing", "volume_unavailable"],
};

/** Number of filters set (besides the text and the view). */
export function activeFilters(c: Criteria): number {
  return (
    Number(c.favorites) +
    Number(c.recent) +
    c.tags.length +
    c.languages.length +
    c.technologies.length +
    c.volumes.length +
    Number(c.github !== "any") +
    c.git.length
  );
}

// ---------------------------------------------------------------- fuzzy

export interface FuzzyMatch {
  score: number;
  /** Positions of the matched characters, for highlighting. */
  indices: number[];
}

const SEPARATORS = new Set([" ", "-", "_", ".", "/", "\\", ":"]);

/**
 * Matches the characters of query in order inside text (case ignored).
 * Consecutive characters, word starts and an early first match score more.
 * Null when some character is missing.
 */
export function fuzzyMatch(query: string, text: string): FuzzyMatch | null {
  const q = query.trim().toLowerCase();
  if (q === "") return { score: 0, indices: [] };
  const t = text.toLowerCase();
  // A plain substring is the best match.
  const at = t.indexOf(q);
  if (at >= 0) {
    const wordStart = at === 0 || SEPARATORS.has(t[at - 1] ?? "");
    return {
      score: 1000 + q.length * 10 + (wordStart ? 50 : 0) - at,
      indices: Array.from({ length: q.length }, (_, i) => at + i),
    };
  }
  const indices: number[] = [];
  let score = 0;
  let from = 0;
  for (const ch of q) {
    if (ch === " ") continue;
    const i = t.indexOf(ch, from);
    if (i < 0) return null;
    const previous = indices.at(-1);
    if (previous !== undefined && i === previous + 1) score += 15;
    if (i === 0 || SEPARATORS.has(t[i - 1] ?? "")) score += 10;
    score -= Math.min(i - from, 10);
    indices.push(i);
    from = i + 1;
  }
  return { score, indices };
}

/** Where the text query was found in a project. */
export interface ProjectMatch {
  score: number;
  title: number[];
  path: number[];
}

/** Searches the name, the path, the tags and the description. */
export function matchProject(p: ProjectSummary, query: string): ProjectMatch | null {
  if (query.trim() === "") return { score: 0, title: [], path: [] };
  const title = fuzzyMatch(query, p.title);
  const path = fuzzyMatch(query, p.path);
  const tag = (p.tags ?? [])
    .map((t) => fuzzyMatch(query, t.name))
    .reduce<FuzzyMatch | null>(
      (best, m) => (m && (!best || m.score > best.score) ? m : best),
      null,
    );
  const description = p.description ? fuzzyMatch(query, p.description) : null;
  // The name counts most; a match spread over a long path counts little.
  const scores = [
    title ? title.score + 200 : null,
    tag ? tag.score + 100 : null,
    path && path.score > 0 ? path.score : null,
    description && description.score > 0 ? description.score - 100 : null,
  ].filter((s): s is number => s !== null);
  if (scores.length === 0) return null;
  return {
    score: Math.max(...scores),
    title: title?.indices ?? [],
    path: path && path.score > 0 ? path.indices : [],
  };
}

// ---------------------------------------------------------------- filters

/** The Git state of a project, the most urgent first; null when unknown. */
export function gitState(p: ProjectSummary): GitFilter | null {
  const g = p.git;
  if (!g || g.checkedAt === 0 || g.errorCode !== "") return null;
  if (g.conflicts > 0) return "conflicts";
  if (g.staged + g.unstaged + g.untracked > 0) return "modified";
  if (g.ahead > 0) return "ahead";
  if (g.behind > 0) return "behind";
  return "clean";
}

function gitMatches(p: ProjectSummary, wanted: readonly GitFilter[]): boolean {
  const g = p.git;
  if (!g || g.checkedAt === 0 || g.errorCode !== "") return false;
  return wanted.some((w) => {
    switch (w) {
      case "conflicts":
        return g.conflicts > 0;
      case "modified":
        return g.staged + g.unstaged + g.untracked > 0;
      case "ahead":
        return g.ahead > 0;
      case "behind":
        return g.behind > 0;
      case "clean":
        return gitState(p) === "clean";
    }
  });
}

export interface Row {
  project: ProjectSummary;
  match: ProjectMatch;
}

/** Applies the criteria; now is used for "recently opened". */
export function filterProjects(
  projects: readonly ProjectSummary[],
  c: Criteria,
  now: number,
): Row[] {
  const statuses = c.view === "all" ? null : VIEW_STATUSES[c.view];
  const recentSince = now - RECENT_DAYS * 24 * 3600 * 1000;
  const rows: Row[] = [];
  for (const p of projects) {
    if (statuses && !statuses.includes(p.status)) continue;
    if (c.favorites && !p.favorite) continue;
    if (c.recent && p.lastOpenedAt < recentSince) continue;
    if (c.tags.length > 0 && !(p.tags ?? []).some((t) => c.tags.includes(t.id))) continue;
    if (c.languages.length > 0 && !c.languages.includes(p.language)) continue;
    const techs = p.technologies ?? [];
    if (c.technologies.length > 0 && !techs.some((t) => c.technologies.includes(t))) continue;
    if (c.volumes.length > 0 && !c.volumes.includes(p.volumeId)) continue;
    if (c.github !== "any" && (p.remote?.github ?? false) !== (c.github === "yes")) continue;
    if (c.git.length > 0 && !gitMatches(p, c.git)) continue;
    const match = matchProject(p, c.text);
    if (!match) continue;
    rows.push({ project: p, match });
  }
  return rows;
}

// ---------------------------------------------------------------- sort

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

const GIT_ORDER: Record<GitFilter, number> = {
  conflicts: 0,
  modified: 1,
  ahead: 2,
  behind: 3,
  clean: 4,
};

/**
 * Sorts the rows. With a text query, the best matches come first; then
 * favorites, then the chosen order.
 */
export function sortRows(rows: Row[], sort: Sort, searching: boolean): Row[] {
  const sign = sort.descending ? -1 : 1;
  const byKey = (a: ProjectSummary, b: ProjectSummary): number => {
    switch (sort.key) {
      case "opened":
        return a.lastOpenedAt - b.lastOpenedAt;
      case "modified":
        return a.lastModifiedAt - b.lastModifiedAt;
      case "discovered":
        return a.createdAt - b.createdAt;
      case "language":
        return collator.compare(a.language || "~", b.language || "~");
      case "git": {
        const sa = gitState(a);
        const sb = gitState(b);
        return (sa ? GIT_ORDER[sa] : 9) - (sb ? GIT_ORDER[sb] : 9);
      }
      default:
        return collator.compare(a.title, b.title);
    }
  };
  return [...rows].sort(
    (a, b) =>
      (searching ? b.match.score - a.match.score : 0) ||
      Number(b.project.favorite) - Number(a.project.favorite) ||
      sign * byKey(a.project, b.project) ||
      collator.compare(a.project.title, b.project.title),
  );
}

// ---------------------------------------------------------------- groups

/** Group of a project; the interface translates the special keys ("~…"). */
export function groupOf(p: ProjectSummary, group: GroupKey): string {
  switch (group) {
    case "language":
      return p.language || "~none";
    case "tag":
      return p.tags?.[0]?.name ?? "~none";
    case "volume":
      return p.volumeId || "~none";
    case "parent": {
      const cut = Math.max(p.path.lastIndexOf("\\"), p.path.lastIndexOf("/"));
      return cut > 0 ? p.path.slice(0, cut) : p.path;
    }
    case "owner":
      return p.remote && p.remote.owner !== "" ? p.remote.owner : "~none";
    case "status":
      return `~status:${p.status}`;
    default:
      return "";
  }
}
