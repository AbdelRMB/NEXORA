/**
 * Shortens a path for a narrow column: the drive or root, an ellipsis, then
 * the last `keep` folders ("D:\…\work\app"). Short paths are returned as is.
 */
export function shortPath(path: string, keep = 2): string {
  const separator = path.includes("\\") ? "\\" : "/";
  const parts = path.split(/[\\/]/).filter((part, i) => part !== "" || i === 0);
  if (parts.length <= keep + 2) return path;
  const root = parts[0] === "" ? "" : (parts[0] ?? "");
  return [root, "…", ...parts.slice(-keep)].join(separator);
}
