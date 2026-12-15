import { describe, expect, it } from "vitest";

import { detectLanguage, NAMESPACES, SUPPORTED_LANGUAGES } from "@/shared/i18n";

type Tree = Record<string, unknown>;

function keys(tree: Tree, prefix = ""): string[] {
  return Object.entries(tree).flatMap(([key, value]) =>
    typeof value === "string" ? [prefix + key] : keys(value as Tree, `${prefix}${key}.`),
  );
}

const files = import.meta.glob<Tree>("../../locales/*/*.json", { eager: true, import: "default" });

describe("detectLanguage", () => {
  it("matches a supported language by its base tag", () => {
    expect(detectLanguage(["fr-CA", "en-US"])).toBe("fr");
  });

  it("falls back to English", () => {
    expect(detectLanguage(["de-DE"])).toBe("en");
    expect(detectLanguage([])).toBe("en");
  });
});

describe.each(NAMESPACES)("namespace %s", (namespace) => {
  const source = files[`../../locales/en/${namespace}.json`];

  it("exists in English", () => {
    expect(source).toBeDefined();
  });

  it.each(SUPPORTED_LANGUAGES)("%s has exactly the English keys", (language) => {
    const translated = files[`../../locales/${language}/${namespace}.json`];
    expect(translated).toBeDefined();
    expect(keys(translated ?? {}).sort()).toEqual(keys(source ?? {}).sort());
  });
});
