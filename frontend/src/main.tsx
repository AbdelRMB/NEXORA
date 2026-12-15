import "@/app/styles.css";

import { QueryClientProvider } from "@tanstack/react-query";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { App } from "@/app/App";
import { initI18n } from "@/shared/i18n";
import { createQueryClient } from "@/shared/lib/query-client";

const root = document.getElementById("root");
if (!root) {
  throw new Error("Root element #root not found");
}

await initI18n();

createRoot(root).render(
  <StrictMode>
    <QueryClientProvider client={createQueryClient()}>
      <App />
    </QueryClientProvider>
  </StrictMode>,
);
