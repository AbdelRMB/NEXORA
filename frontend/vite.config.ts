/// <reference types="vitest/config" />
import { fileURLToPath, URL } from "node:url";

import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import wails from "@wailsio/runtime/plugins/vite";
import { defineConfig, type Plugin } from "vite";

// Strict Content Security Policy for production builds only. The Vite dev
// server injects inline scripts for hot reload, which this policy would block.
const CONTENT_SECURITY_POLICY = [
  "default-src 'self'",
  "script-src 'self'",
  "style-src 'self' 'unsafe-inline'",
  // Avatars of the connected GitHub account and of collaborators.
  "img-src 'self' data: https://avatars.githubusercontent.com",
  "font-src 'self'",
  "connect-src 'self'",
  "object-src 'none'",
  "base-uri 'none'",
  "form-action 'none'",
  "frame-ancestors 'none'",
].join("; ");

function contentSecurityPolicy(): Plugin {
  return {
    name: "nexora:csp",
    apply: "build",
    transformIndexHtml: () => [
      {
        tag: "meta",
        attrs: { "http-equiv": "Content-Security-Policy", content: CONTENT_SECURITY_POLICY },
        injectTo: "head-prepend",
      },
    ],
  };
}

const src = (path: string) => fileURLToPath(new URL(path, import.meta.url));

export default defineConfig(({ mode }) => {
  // "web": the UI runs in a normal browser without the Go backend.
  // "test": Vitest. Both use the mocked bindings.
  const mockBackend = mode === "web" || mode === "test";

  return {
    server: {
      host: "127.0.0.1",
      port: Number(process.env.WAILS_VITE_PORT) || 9245,
      strictPort: true,
    },
    resolve: {
      alias: [
        ...(mockBackend
          ? [{ find: /^@\/shared\/lib\/bindings$/, replacement: src("./src/mocks/bindings.ts") }]
          : []),
        { find: "@/app", replacement: src("./src/app") },
        { find: "@/shared", replacement: src("./src/shared") },
        { find: "@/features", replacement: src("./src/features") },
        { find: "@/locales", replacement: src("./src/locales") },
        { find: "@/mocks", replacement: src("./src/mocks") },
        { find: "@/test", replacement: src("./src/test") },
        { find: "@/bindings", replacement: src("./bindings") },
      ],
    },
    plugins: [react(), tailwindcss(), wails("./bindings"), contentSecurityPolicy()],
    // The bundle is served from disk by the application, not downloaded: one large
    // chunk costs nothing at startup.
    build: { chunkSizeWarningLimit: 1500 },
    test: {
      environment: "jsdom",
      setupFiles: ["./src/test/setup.ts"],
      restoreMocks: true,
    },
  };
});
