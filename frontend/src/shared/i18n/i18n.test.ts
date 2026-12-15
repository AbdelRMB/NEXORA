import { describe, expect, it } from "vitest";

import { detectLanguage, resources } from "@/shared/i18n";

interface Tree {
  [key: string]: string | Tree;
}

function keys(tree: Tree, prefix = ""): string[] {
  return Object.entries(tree).flatMap(([key, value]) =>
    typeof value === "string" ? [prefix + key] : keys(value, `${prefix}${key}.`),
  );
}

describe("detectLanguage", () => {
  it("matches a supported language by its base tag", () => {
    expect(detectLanguage(["fr-CA", "en-US"])).toBe("fr");
  });

  it("falls back to English", () => {
    expect(detectLanguage(["de-DE"])).toBe("en");
    expect(detectLanguage([])).toBe("en");
  });
});

describe("translations", () => {
  const source = keys(resources.en.common).sort();

  it.each(Object.keys(resources))("%s has exactly the English keys", (language) => {
    const translated = keys(resources[language as keyof typeof resources].common).sort();
    expect(translated).toEqual(source);
  });
});
