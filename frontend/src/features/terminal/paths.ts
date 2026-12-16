/** A file path found in a line of terminal output. */
export interface PathMatch {
  /** Offsets of the clickable text in the line (end excluded). */
  start: number;
  end: number;
  path: string;
  line: number;
  column: number;
}

// A path: optional drive or "./" prefix, then segments separated by "\" or
// "/". Spaces end a path (they are ambiguous in output). Then an optional
// location: "file.go:12:5" (compilers, linters) or "File.cs(12,5)"
// (MSBuild).
const PATH =
  /(?<![\w/\\.:-])((?:[A-Za-z]:[\\/]|\.{1,2}[\\/])?(?:[\w.@+-]+[\\/])*[\w.@+-]+)(?::(\d+)(?::(\d+))?|\((\d+)(?:,\s*(\d+))?\))?/g;
const URL = /\b[a-z][a-z0-9+.-]*:\/\/\S+/gi;
const ABSOLUTE = /^[A-Za-z]:[\\/]/;
const EXTENSION = /\.[A-Za-z0-9]{1,12}$/;

/**
 * Finds the file paths of a line: absolute Windows paths, and relative
 * paths with a folder and a file extension ("src/app.ts", ".\build.ps1"),
 * with their line and column when printed. URLs are left to the link
 * addon. Whether the file exists is checked when it is clicked.
 */
export function findPaths(text: string): PathMatch[] {
  const urls = [...text.matchAll(URL)].map((m) => [m.index, m.index + m[0].length] as const);
  const out: PathMatch[] = [];
  for (const m of text.matchAll(PATH)) {
    const path = (m[1] ?? "").replace(/[.,;]+$/, "");
    const start = m.index;
    const location = m[2] ?? m[4];
    const end = location === undefined ? start + path.length : start + m[0].length;
    if (urls.some(([a, b]) => start < b && end > a)) continue;
    const absolute = ABSOLUTE.test(path);
    const relative = /[\\/]/.test(path) && EXTENSION.test(path);
    if (!absolute && !relative) continue;
    out.push({
      start,
      end,
      path,
      line: Number(location ?? 0),
      column: Number(m[3] ?? m[5] ?? 0),
    });
  }
  return out;
}
