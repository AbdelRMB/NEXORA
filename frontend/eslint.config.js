import js from "@eslint/js";
import { defineConfig, globalIgnores } from "eslint/config";
import prettier from "eslint-config-prettier";
import i18next from "eslint-plugin-i18next";
import reactHooks from "eslint-plugin-react-hooks";
import simpleImportSort from "eslint-plugin-simple-import-sort";
import globals from "globals";
import tseslint from "typescript-eslint";

const RAW_BINDINGS = {
  regex: "^@/(bindings/|shared/lib/bindings$)",
  message: "Call the backend through @/shared/lib/ipc.",
};
const DEEP_FEATURE_IMPORT = {
  regex: "^@/features/[^/]+/.+",
  message: "Import a feature through its public index (@/features/<name>) only.",
};

export default defineConfig([
  globalIgnores(["dist", "bindings", "node_modules"]),
  js.configs.recommended,
  tseslint.configs.strictTypeChecked,
  tseslint.configs.stylisticTypeChecked,
  reactHooks.configs.flat.recommended,
  {
    languageOptions: {
      globals: globals.browser,
      parserOptions: { projectService: true, tsconfigRootDir: import.meta.dirname },
    },
    plugins: { "simple-import-sort": simpleImportSort, i18next },
    rules: {
      "simple-import-sort/imports": "error",
      "simple-import-sort/exports": "error",
      "no-console": ["error", { allow: ["debug", "warn", "error"] }],
      "no-restricted-imports": ["error", { patterns: [RAW_BINDINGS, DEEP_FEATURE_IMPORT] }],
      // Every user-visible string goes through a translation key.
      "i18next/no-literal-string": [
        "error",
        {
          mode: "jsx-only",
          "jsx-attributes": {
            include: ["title", "alt", "placeholder", "label", "aria-label", "aria-description"],
          },
        },
      ],
    },
  },
  {
    // Build and check scripts report on the console.
    files: ["scripts/**"],
    rules: { "no-console": "off" },
  },
  {
    // The IPC client and the backend event subscription are the only
    // modules allowed to use the raw bindings.
    files: [
      "src/shared/lib/ipc.ts",
      "src/shared/lib/events.ts",
      "src/shared/lib/bindings.ts",
      "src/mocks/**",
    ],
    rules: { "no-restricted-imports": ["error", { patterns: [DEEP_FEATURE_IMPORT] }] },
  },
  {
    files: ["**/*.test.{ts,tsx}", "src/test/**", "src/mocks/**"],
    rules: { "i18next/no-literal-string": "off" },
  },
  {
    files: ["**/*.js"],
    extends: [tseslint.configs.disableTypeChecked],
    languageOptions: { globals: globals.node },
  },
  prettier,
]);
