import { useTranslation } from "react-i18next";
import { create } from "zustand";

import { ipc } from "@/shared/lib/ipc";
import { ConfirmDialog } from "@/shared/ui";

/**
 * Links to GitHub open in the browser only after a confirmation that shows
 * the address: content from GitHub never opens anything by itself.
 */
export const useExternalLink = create<{
  url: string | null;
  open: (url: string) => void;
  close: () => void;
}>((set) => ({
  url: null,
  open: (url) => {
    set({ url });
  },
  close: () => {
    set({ url: null });
  },
}));

/** Only https links to GitHub are proposed. */
export function isGitHubURL(url: string): boolean {
  try {
    const u = new URL(url);
    return (
      u.protocol === "https:" && (u.hostname === "github.com" || u.hostname.endsWith(".github.com"))
    );
  } catch {
    return false;
  }
}

/** Mounted once by the shell. */
export function ExternalLinkDialog() {
  const { t } = useTranslation();
  const url = useExternalLink((s) => s.url);
  const close = useExternalLink((s) => s.close);
  return (
    <ConfirmDialog
      open={url !== null}
      onOpenChange={(open) => {
        if (!open) close();
      }}
      danger={false}
      title={t("github:external.title")}
      description={t("github:external.description")}
      consequences={url ? [url] : []}
      confirmLabel={t("github:external.open")}
      onConfirm={async () => {
        if (url && isGitHubURL(url)) await ipc.browser.openURL(url);
      }}
    />
  );
}
