import { useQuery } from "@tanstack/react-query";
import { AlertTriangle, Archive } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { type GitDetails, ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { Button, ConfirmDialog, toast } from "@/shared/ui";

import { useGitMutation } from "./hooks";

/** The operation in progress, with Continue and Abort (confirmed). */
export function OperationBanner({
  projectId,
  details,
}: {
  projectId: string;
  details: GitDetails;
}) {
  const { t } = useTranslation();
  const [aborting, setAborting] = useState(false);
  const run = useGitMutation(
    projectId,
    (abort: boolean) => ipc.git.continueOperation(projectId, abort),
    {
      onSuccess: (_, abort) =>
        toast.success(abort ? t("git:operation.aborted") : t("git:operation.continued")),
    },
  );
  if (details.operation === "") return null;
  const conflicts = details.status.conflicts;
  const canContinue = details.operation !== "bisect" && conflicts === 0;
  return (
    <div
      role="status"
      className="border-border bg-warning/10 text-warning flex items-center gap-2 border-b px-3 py-1.5 text-xs"
    >
      <AlertTriangle aria-hidden className="size-3.5 shrink-0" />
      <span className="flex-1">
        {t(`git:view.operation.${details.operation}`)}
        {conflicts > 0 && <> {t("git:operation.conflictsLeft", { count: conflicts })}</>}
      </span>
      {details.operation !== "bisect" && (
        <>
          <Button
            size="xs"
            variant="primary"
            disabled={!canContinue}
            loading={run.isPending}
            onClick={() => {
              run.mutate(false);
            }}
          >
            {t("git:operation.continue")}
          </Button>
          <Button
            size="xs"
            variant="secondary"
            onClick={() => {
              setAborting(true);
            }}
          >
            {t("git:operation.abort")}
          </Button>
        </>
      )}
      <ConfirmDialog
        open={aborting}
        onOpenChange={setAborting}
        title={t("git:operation.abortTitle")}
        consequences={[t("git:operation.abortWhat")]}
        confirmLabel={t("git:operation.abort")}
        onConfirm={async () => {
          await run.mutateAsync(true);
        }}
      />
    </div>
  );
}

/** Changes left on this branch ("Leave my changes"): restore or discard. */
export function LeftChangesBanner({ projectId, branch }: { projectId: string; branch: string }) {
  const { t } = useTranslation();
  const [discarding, setDiscarding] = useState(false);
  const left = useQuery({
    queryKey: [...queryKeys.git.project(projectId), "left", branch],
    queryFn: () => ipc.git.leftChanges(projectId),
  });
  const restore = useGitMutation(
    projectId,
    (index: number) => ipc.git.stashApply(projectId, index, true),
    {
      onSuccess: () => toast.success(t("git:left.restored")),
    },
  );
  const drop = useGitMutation(projectId, (index: number) => ipc.git.stashDrop(projectId, index));
  const index = left.data ?? -1;
  if (index < 0) return null;
  return (
    <div
      role="status"
      className="border-border bg-info/10 text-info flex items-center gap-2 border-b px-3 py-1.5 text-xs"
    >
      <Archive aria-hidden className="size-3.5 shrink-0" />
      <span className="flex-1">{t("git:left.message", { branch })}</span>
      <Button
        size="xs"
        variant="primary"
        loading={restore.isPending}
        onClick={() => {
          restore.mutate(index);
        }}
      >
        {t("git:left.restore")}
      </Button>
      <Button
        size="xs"
        variant="ghost"
        onClick={() => {
          setDiscarding(true);
        }}
      >
        {t("git:left.discard")}
      </Button>
      <ConfirmDialog
        open={discarding}
        onOpenChange={setDiscarding}
        title={t("git:left.discardTitle")}
        consequences={[t("git:left.discardWhat", { branch })]}
        confirmLabel={t("git:left.discard")}
        onConfirm={async () => {
          await drop.mutateAsync(index);
        }}
      />
    </div>
  );
}
