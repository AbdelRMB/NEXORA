import { useEffect } from "react";
import { useTranslation } from "react-i18next";

import { onBackendEvent } from "@/shared/lib/events";
import { ConfirmDialog } from "@/shared/ui";

import { terminalManager } from "../manager";
import { useTerminals } from "../store";

/** Lines of a multi-line paste shown in its confirmation. */
const PREVIEW_LINES = 5;

/** Confirmations of the terminals, mounted once by the shell. */
export function TerminalDialogs() {
  const { t } = useTranslation();
  const pending = useTerminals((s) => s.pendingPaste);
  const confirmation = useTerminals((s) => s.confirmation);
  useEffect(
    () =>
      onBackendEvent("terminal.closeRequested", ({ busy }) => {
        useTerminals.setState({ confirmation: { kind: "closeApp", busy } });
      }),
    [],
  );
  const lines = (pending?.text ?? "").replace(/[\r\n]+$/, "").split(/\r\n|\r|\n/);
  return (
    <>
      <ConfirmDialog
        open={pending !== null}
        onOpenChange={(open) => {
          if (!open) terminalManager.cancelPaste();
        }}
        danger={false}
        title={t("terminal:paste.title", { count: lines.length })}
        description={t("terminal:paste.description")}
        consequences={[
          lines.slice(0, PREVIEW_LINES).join("\n") + (lines.length > PREVIEW_LINES ? "\n…" : ""),
        ]}
        confirmLabel={t("terminal:paste.confirm")}
        onConfirm={() => {
          terminalManager.confirmPaste();
        }}
      />
      <ConfirmDialog
        open={confirmation !== null}
        onOpenChange={(open) => {
          if (!open) terminalManager.cancelConfirmation();
        }}
        title={
          confirmation?.kind === "closeApp"
            ? t("terminal:close.appTitle")
            : t("terminal:close.sessionTitle")
        }
        consequences={[
          confirmation?.kind === "closeApp"
            ? t("terminal:close.appBusy", { count: confirmation.busy })
            : t("terminal:close.sessionBusy", {
                program: confirmation?.kind === "closeSession" ? confirmation.program : "",
              }),
        ]}
        confirmLabel={
          confirmation?.kind === "closeApp" ? t("terminal:close.quit") : t("terminal:close.confirm")
        }
        onConfirm={async () => {
          await terminalManager.confirm();
        }}
      />
    </>
  );
}
