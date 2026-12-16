import { Box, FileCode2, type LucideIcon } from "lucide-react";

import { cn } from "@/shared/ui/cn";
import { Icon, ICON_PIXELS, type IconSize } from "@/shared/ui/Icon";
import { TECH_LOGOS } from "@/shared/ui/tech-logos";

/**
 * Names of the technologies detected by discovery that have no logo. They
 * are proper nouns: they are not translated.
 */
const TECH_NAMES: Readonly<Record<string, string>> = {
  deno: "Deno",
  yarn: "Yarn",
  rust: "Rust",
  java: "Java",
  php: "PHP",
  ruby: "Ruby",
  meson: "Meson",
  make: "Make",
  tauri: "Tauri",
  javascript: "JavaScript",
  c: "C",
  cpp: "C++",
  objectivec: "Objective-C",
  scala: "Scala",
  groovy: "Groovy",
  erlang: "Erlang",
  haskell: "Haskell",
  lua: "Lua",
  zig: "Zig",
  nim: "Nim",
  julia: "Julia",
  r: "R",
  clojure: "Clojure",
  vue: "Vue",
  svelte: "Svelte",
  shell: "Shell",
  powershell: "PowerShell",
  sql: "SQL",
};

/** Technologies that are languages: their generic icon is a code file. */
const LANGUAGES = new Set([
  "deno",
  "rust",
  "java",
  "php",
  "ruby",
  "javascript",
  "c",
  "cpp",
  "objectivec",
  "scala",
  "groovy",
  "erlang",
  "haskell",
  "lua",
  "zig",
  "nim",
  "julia",
  "r",
  "clojure",
  "vue",
  "svelte",
  "shell",
  "powershell",
  "sql",
]);

/** Display name of a technology identifier ("typescript" → "TypeScript"). */
export function techName(technology: string): string {
  return (
    TECH_LOGOS[technology]?.title ??
    TECH_NAMES[technology] ??
    technology.charAt(0).toUpperCase() + technology.slice(1)
  );
}

export interface TechIconProps {
  /** Technology identifier, as detected by discovery ("go", "node"…). */
  technology: string;
  size?: IconSize;
  /** Gives the icon the technology name as accessible name. */
  labelled?: boolean;
  className?: string;
}

/**
 * Logo of a language or technology, from the local set (DS-004), in the
 * current text colour. Technologies without a logo get a generic icon.
 */
export function TechIcon({ technology, size = "md", labelled = false, className }: TechIconProps) {
  const logo = TECH_LOGOS[technology];
  const label = labelled ? techName(technology) : undefined;
  if (!logo) {
    const fallback: LucideIcon = LANGUAGES.has(technology) ? FileCode2 : Box;
    return (
      <Icon
        icon={fallback}
        size={size}
        {...(label ? { label } : {})}
        {...(className ? { className } : {})}
      />
    );
  }
  const px = ICON_PIXELS[size];
  return (
    <svg
      viewBox="0 0 24 24"
      width={px}
      height={px}
      fill="currentColor"
      focusable="false"
      className={cn("shrink-0", className)}
      {...(label ? { role: "img", "aria-label": label } : { "aria-hidden": true })}
    >
      <path d={logo.path} />
    </svg>
  );
}
