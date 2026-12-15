/** Lower case without diacritics: "Thème" -> "theme". */
export function normalize(text: string): string {
  return text
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase();
}

/**
 * Ranks a command for the palette query: a word that starts with the query
 * first, then the query anywhere, then its letters in order. 0 hides it.
 */
export function scoreCommand(texts: readonly string[], query: string): number {
  const q = normalize(query.trim());
  if (!q) return 1;
  const text = normalize(texts.join(" "));
  const index = text.indexOf(q);
  if (index === 0 || (index > 0 && /[\s.:-]/.test(text[index - 1] ?? ""))) return 1;
  if (index > 0) return 0.7;
  let matched = 0;
  for (const char of text) {
    if (char === q[matched]) matched++;
    if (matched === q.length) return 0.2;
  }
  return 0;
}
