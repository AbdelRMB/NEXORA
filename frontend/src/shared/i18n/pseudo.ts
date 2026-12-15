/**
 * Pseudo-localisation: a test language ("en-XA") that shows the English
 * texts accented, 40 % longer and wrapped in ⟦ ⟧. A visible text without the
 * brackets was not translated; a clipped bracket shows a layout that cannot
 * absorb longer translations.
 */
export const PSEUDO_LANGUAGE = "en-XA";

const ACCENTED: Record<string, string> = {
  a: "á",
  b: "ƀ",
  c: "ç",
  d: "ð",
  e: "é",
  g: "ĝ",
  h: "ĥ",
  i: "í",
  k: "ķ",
  l: "ļ",
  n: "ñ",
  o: "ó",
  r: "ŕ",
  s: "š",
  t: "ţ",
  u: "ú",
  w: "ŵ",
  y: "ý",
  z: "ž",
  A: "Á",
  C: "Ç",
  D: "Ð",
  E: "É",
  G: "Ĝ",
  I: "Í",
  N: "Ñ",
  O: "Ó",
  S: "Š",
  U: "Ú",
  Y: "Ý",
};

export function pseudoLocalize(text: string): string {
  const accented = text.replace(/[A-Za-z]/g, (char) => ACCENTED[char] ?? char);
  const padding = "·".repeat(Math.ceil(text.length * 0.4));
  return `⟦${accented}${padding}⟧`;
}
