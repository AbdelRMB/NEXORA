import { createMemoryHistory } from "@tanstack/react-router";
import { render, screen } from "@testing-library/react";
import { afterAll, beforeAll, describe, expect, it } from "vitest";

import { App } from "@/app/App";
import { createAppRouter } from "@/app/router";
import { mockAppInfo, mockProject, mockProjects } from "@/mocks/bindings";
import i18n, { initI18n } from "@/shared/i18n";
import { PSEUDO_LANGUAGE } from "@/shared/i18n/pseudo";

/** Texts that come from data, not from translations. */
const DATA = new Set([mockAppInfo.version, mockAppInfo.commit, "demo"]);

function untranslatedTexts(root: Element): string[] {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const found: string[] = [];
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const text = node.textContent?.trim() ?? "";
    const parent = node.parentElement;
    // The terminal shows the output of the shell: data, not interface text.
    const data = parent?.closest('dd, kbd, [data-selectable], [data-shortcut-scope="terminal"]');
    if (!text || data || DATA.has(text)) continue;
    if (/[A-Za-z]/.test(text) && !text.includes("⟦")) found.push(text);
  }
  return found;
}

describe("pseudo-localisation", () => {
  beforeAll(async () => {
    await initI18n(PSEUDO_LANGUAGE);
  });
  afterAll(async () => {
    await i18n.changeLanguage("en");
  });

  it.each(["/dashboard", "/settings/general", "/settings/appearance", "/projects/demo/git"])(
    "translates every visible text of %s",
    async (path) => {
      mockProjects.push(mockProject({ id: "demo", name: "demo", title: "demo" }));
      const router = createAppRouter(createMemoryHistory({ initialEntries: [path] }));
      const { container } = render(<App router={router} />);
      await screen.findAllByRole("heading", { level: 1 });
      expect(untranslatedTexts(container)).toEqual([]);
    },
  );
});
