import { useQueryClient } from "@tanstack/react-query";
import { Play } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { queryKeys } from "@/shared/lib/query-keys";
import { Button, CodeBlock, Dialog, RadioGroup, useAppErrorHandler } from "@/shared/ui";

import { approveRun, type RunTarget, useConsent } from "../commands";
import { activeSessionId } from "../store";

/** Shows the exact command, its folder and its terminal before it runs. */
export function ConsentDialog() {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const onError = useAppErrorHandler();
  const request = useConsent((s) => s.request);
  const [target, setTarget] = useState<RunTarget>("new");
  const [busy, setBusy] = useState(false);
  if (!request) return null;
  const name = request.kind === "saved" ? request.command.name : request.suggestion.name;
  const command = request.kind === "saved" ? request.command.command : request.suggestion.command;
  const dir = request.kind === "saved" ? request.command.dir : request.suggestion.dir;
  const run = async (remember: boolean) => {
    setBusy(true);
    try {
      await approveRun(remember, target);
      await queryClient.invalidateQueries({ queryKey: queryKeys.terminal.all });
    } catch (error) {
      onError(error);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) useConsent.setState({ request: null });
      }}
      size="md"
      title={t("terminal:consent.title", { name })}
      description={
        request.kind === "suggestion"
          ? t("terminal:consent.suggestion")
          : t("terminal:consent.first")
      }
      footer={
        <>
          {request.kind === "saved" && (
            <Button variant="secondary" disabled={busy} onClick={() => void run(true)}>
              {t("terminal:consent.runRemember")}
            </Button>
          )}
          <Button variant="primary" icon={Play} loading={busy} onClick={() => void run(false)}>
            {t("terminal:consent.run")}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-3">
        <CodeBlock code={command} language="bash" />
        <dl className="text-muted grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-sm">
          <dt>{t("terminal:consent.folder")}</dt>
          <dd className="font-mono text-xs" data-selectable>
            {dir === "" ? t("terminal:consent.projectRoot") : dir}
          </dd>
          <dt>{t("terminal:consent.shell")}</dt>
          <dd>
            {request.kind === "saved" && request.command.profileId !== ""
              ? t("terminal:consent.profileShell")
              : t("terminal:consent.defaultShell")}
          </dd>
        </dl>
        {activeSessionId() !== null && (
          <RadioGroup
            label={t("terminal:consent.where")}
            value={target}
            onValueChange={setTarget}
            options={[
              { value: "new", label: t("terminal:consent.newTerminal") },
              { value: "active", label: t("terminal:consent.activeTerminal") },
            ]}
          />
        )}
      </div>
    </Dialog>
  );
}
