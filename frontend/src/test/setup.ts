import "@testing-library/jest-dom/vitest";

import { cleanup } from "@testing-library/react";
import { afterEach, vi } from "vitest";

import { resetGitStores } from "@/features/git";
import { resetGitHubStores } from "@/features/github";
import { resetProjectList } from "@/features/projects";
import { terminalController } from "@/features/terminal";
import { resetMocks } from "@/mocks/bindings";

// jsdom lacks a few browser APIs used by Radix, cmdk, the router and the
// virtualised lists.
vi.stubGlobal("scrollTo", vi.fn());
const noop = vi.fn();

if (!("ResizeObserver" in globalThis)) {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe = noop;
      unobserve = noop;
      disconnect = noop;
    },
  );
}

for (const method of [
  "scrollIntoView",
  "hasPointerCapture",
  "setPointerCapture",
  "releasePointerCapture",
] as const) {
  if (!(method in Element.prototype)) {
    Object.defineProperty(Element.prototype, method, { value: vi.fn(() => false), writable: true });
  }
}

{
  // jsdom has no matchMedia: the system theme is "dark" in tests.
  Object.defineProperty(window, "matchMedia", {
    writable: true,
    value: (query: string) => ({
      matches: false,
      media: query,
      onchange: null,
      addEventListener: noop,
      removeEventListener: noop,
      // Deprecated forms, still used by xterm.js.
      addListener: noop,
      removeListener: noop,
      dispatchEvent: () => false,
    }),
  });
}

afterEach(() => {
  terminalController.reset();
  resetProjectList();
  resetGitStores();
  resetGitHubStores();
  resetMocks();
  cleanup();
  localStorage.clear();
});
