import "@/app/styles.css";

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { App } from "@/app/App";
import { router } from "@/app/router";
import { initI18n } from "@/shared/i18n";

const root = document.getElementById("root");
if (!root) {
  throw new Error("Root element #root not found");
}

await initI18n();

createRoot(root).render(
  <StrictMode>
    <App router={router} />
  </StrictMode>,
);
