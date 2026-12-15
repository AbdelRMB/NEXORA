import "@/app/styles.css";

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { App } from "@/app/App";
import { router } from "@/app/router";
import { initI18n } from "@/shared/i18n";
import { installGlobalErrorReporting } from "@/shared/lib/report";
import { loadPreferences } from "@/shared/settings/preferences";

const root = document.getElementById("root");
if (!root) {
  throw new Error("Root element #root not found");
}

installGlobalErrorReporting();
// The backend holds the preferences; load them before the first render.
await loadPreferences();
await initI18n();

createRoot(root).render(
  <StrictMode>
    <App router={router} />
  </StrictMode>,
);
