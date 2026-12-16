import { useCallback } from "react";
import { useTranslation } from "react-i18next";

import type { TerminalShell } from "@/shared/lib/ipc";

/** Name of a shell in the interface. */
export function useShellLabel() {
  const { t } = useTranslation();
  return useCallback(
    (shell: TerminalShell): string => {
      switch (shell.kind) {
        case "pwsh":
          return shell.version === ""
            ? t("terminal:shells.pwsh")
            : t("terminal:shells.pwshVersion", { version: shell.version });
        case "powershell":
          return t("terminal:shells.powershell");
        case "cmd":
          return t("terminal:shells.cmd");
        case "gitbash":
          return t("terminal:shells.gitbash");
        case "wsl":
          return t("terminal:shells.wsl", { distro: shell.distro });
        default:
          return t("terminal:shells.custom");
      }
    },
    [t],
  );
}
