// Screenshots of the main screens in the pseudo-language en-XA (texts 40 %
// longer, accented, between ⟦ ⟧), to check that no layout cuts a longer
// translation. Runs against the browser-only mode (pnpm dev:web).
//
//   pnpm dev:web &
//   pnpm screenshots:pseudo            (PLAYWRIGHT_CHANNEL=msedge to use Edge)
//
// The images go to pseudo-screenshots/. The script fails when a screen
// shows a text that is not translated (no ⟦ ⟧).
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

import { chromium } from "playwright";

const root = fileURLToPath(new URL("..", import.meta.url));
const base = process.env.PSEUDO_URL ?? "http://127.0.0.1:9245";
const out = join(root, "pseudo-screenshots");
const routes = [
  "/dashboard",
  "/projects",
  "/settings/general",
  "/settings/appearance",
  "/settings/projects",
  "/settings/terminal",
];

mkdirSync(out, { recursive: true });
const browser = await chromium.launch(
  process.env.PLAYWRIGHT_CHANNEL ? { channel: process.env.PLAYWRIGHT_CHANNEL } : {},
);
const problems = [];
try {
  for (const theme of ["light", "dark"]) {
    const page = await browser.newPage({
      viewport: { width: 1280, height: 800 },
      colorScheme: theme,
    });
    for (const route of routes) {
      await page.goto(`${base}/?lang=en-XA#${route}`);
      await page.locator("h1").first().waitFor();
      await page.waitForTimeout(300); // queries and fonts
      const name = `${route.slice(1).replaceAll("/", "-")}-${theme}.png`;
      await page.screenshot({ path: join(out, name), fullPage: true });
      const untranslated = await page.evaluate(() => {
        const found = [];
        const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
        for (let node = walker.nextNode(); node; node = walker.nextNode()) {
          const text = node.textContent?.trim() ?? "";
          const parent = node.parentElement;
          if (!text || !/[A-Za-z]/.test(text) || text.includes("⟦")) continue;
          if (parent?.closest("dd, kbd, [data-selectable], [data-shortcut-scope], script, style"))
            continue;
          if (parent && getComputedStyle(parent).visibility === "hidden") continue;
          found.push(text);
        }
        return found;
      });
      if (untranslated.length > 0)
        problems.push(`${route} (${theme}): ${untranslated.join(" | ")}`);
      console.log(`✓ ${name}`);
    }
    await page.close();
  }
} finally {
  await browser.close();
}
if (problems.length > 0) {
  console.error(`\nTexts without translation:\n${problems.join("\n")}`);
  process.exit(1);
}
