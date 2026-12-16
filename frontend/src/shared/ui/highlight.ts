/**
 * Syntax highlighting with Shiki, loaded on first use: the core, the two
 * themes and each grammar are separate chunks. The JavaScript regex engine
 * is used (no WebAssembly, nothing to allow in the CSP).
 */
import type { HighlighterCore, LanguageRegistration, ThemedToken } from "shiki/core";

/** Grammars that can be loaded, by language name and its aliases. */
const LANGUAGES: Record<string, () => Promise<{ default: LanguageRegistration[] }>> = {
  typescript: () => import("shiki/langs/typescript.mjs"),
  tsx: () => import("shiki/langs/tsx.mjs"),
  javascript: () => import("shiki/langs/javascript.mjs"),
  jsx: () => import("shiki/langs/jsx.mjs"),
  json: () => import("shiki/langs/json.mjs"),
  jsonc: () => import("shiki/langs/jsonc.mjs"),
  go: () => import("shiki/langs/go.mjs"),
  rust: () => import("shiki/langs/rust.mjs"),
  python: () => import("shiki/langs/python.mjs"),
  java: () => import("shiki/langs/java.mjs"),
  kotlin: () => import("shiki/langs/kotlin.mjs"),
  csharp: () => import("shiki/langs/csharp.mjs"),
  c: () => import("shiki/langs/c.mjs"),
  cpp: () => import("shiki/langs/cpp.mjs"),
  php: () => import("shiki/langs/php.mjs"),
  ruby: () => import("shiki/langs/ruby.mjs"),
  swift: () => import("shiki/langs/swift.mjs"),
  bash: () => import("shiki/langs/bash.mjs"),
  powershell: () => import("shiki/langs/powershell.mjs"),
  yaml: () => import("shiki/langs/yaml.mjs"),
  toml: () => import("shiki/langs/toml.mjs"),
  ini: () => import("shiki/langs/ini.mjs"),
  xml: () => import("shiki/langs/xml.mjs"),
  html: () => import("shiki/langs/html.mjs"),
  css: () => import("shiki/langs/css.mjs"),
  markdown: () => import("shiki/langs/markdown.mjs"),
  sql: () => import("shiki/langs/sql.mjs"),
  diff: () => import("shiki/langs/diff.mjs"),
  dockerfile: () => import("shiki/langs/dockerfile.mjs"),
  makefile: () => import("shiki/langs/makefile.mjs"),
};

const ALIASES: Record<string, string> = {
  ts: "typescript",
  js: "javascript",
  mjs: "javascript",
  cjs: "javascript",
  py: "python",
  rs: "rust",
  kt: "kotlin",
  cs: "csharp",
  "c++": "cpp",
  rb: "ruby",
  sh: "bash",
  shell: "bash",
  zsh: "bash",
  ps1: "powershell",
  yml: "yaml",
  md: "markdown",
  docker: "dockerfile",
  make: "makefile",
};

/** The grammar name for a language or file extension, or null. */
export function resolveLanguage(language: string): string | null {
  const name = language.trim().toLowerCase().replace(/^\./, "");
  const resolved = ALIASES[name] ?? name;
  return resolved in LANGUAGES ? resolved : null;
}

let highlighter: Promise<HighlighterCore> | null = null;

function load(): Promise<HighlighterCore> {
  highlighter ??= (async () => {
    const [{ createHighlighterCore }, { createJavaScriptRegexEngine }] = await Promise.all([
      import("shiki/core"),
      import("shiki/engine/javascript"),
    ]);
    return createHighlighterCore({
      themes: [import("shiki/themes/github-light.mjs"), import("shiki/themes/github-dark.mjs")],
      langs: [],
      engine: createJavaScriptRegexEngine(),
    });
  })();
  return highlighter;
}

/** One coloured piece of a line: light and dark colours. */
export interface CodeToken {
  content: string;
  light?: string;
  dark?: string;
}

function colors(token: ThemedToken): CodeToken {
  const style = token.htmlStyle ?? {};
  return {
    content: token.content,
    ...(style["--shiki-light"] ? { light: style["--shiki-light"] } : {}),
    ...(style["--shiki-dark"] ? { dark: style["--shiki-dark"] } : {}),
  };
}

/**
 * Tokenises code: one array of tokens per line. Unknown languages, or a
 * failure, give null (the code is then shown as plain text).
 */
export async function highlight(code: string, language: string): Promise<CodeToken[][] | null> {
  const lang = resolveLanguage(language);
  if (!lang) return null;
  try {
    const core = await load();
    if (!core.getLoadedLanguages().includes(lang)) {
      const loader = LANGUAGES[lang];
      if (!loader) return null;
      await core.loadLanguage(loader());
    }
    const tokens = core.codeToTokens(code, {
      lang,
      themes: { light: "github-light", dark: "github-dark" },
      defaultColor: false,
    });
    return tokens.tokens.map((line) => line.map(colors));
  } catch {
    return null;
  }
}
