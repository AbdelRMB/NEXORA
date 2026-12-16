import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { DatabaseBackup, FolderOpen, History } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { bool, num, useSettingValues } from "@/app/views/settings/setting-values";
import { SettingsSection } from "@/app/views/settings/SettingsLayout";
import { useFormat } from "@/shared/i18n/format";
import { type BackupFile, ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  Badge,
  Button,
  ConfirmDialog,
  Field,
  NumberInput,
  Switch,
  toast,
  useAppErrorHandler,
} from "@/shared/ui";

const KIND_LABELS: Record<string, string> = {
  daily: "settings:backups.kinds.daily",
  manual: "settings:backups.kinds.manual",
  migration: "settings:backups.kinds.migration",
  beforeRestore: "settings:backups.kinds.beforeRestore",
};

/** Backups of the database: list, manual backup, restore, settings. */
export function BackupsSection() {
  const { t } = useTranslation();
  const format = useFormat();
  const queryClient = useQueryClient();
  const onError = useAppErrorHandler();
  const { values, set } = useSettingValues();
  const [restoring, setRestoring] = useState<BackupFile | null>(null);
  const backups = useQuery({ queryKey: queryKeys.backups.all, queryFn: ipc.backup.list });
  const create = useMutation({
    mutationFn: ipc.backup.create,
    onError,
    onSuccess: () => {
      toast.success(t("settings:backups.created"));
    },
    onSettled: () => queryClient.invalidateQueries({ queryKey: queryKeys.backups.all }),
  });
  const list = backups.data ?? [];

  return (
    <SettingsSection
      title={t("settings:backups.title")}
      description={t("settings:backups.description")}
    >
      <div className="flex gap-2">
        <Button
          icon={DatabaseBackup}
          loading={create.isPending}
          onClick={() => {
            create.mutate();
          }}
        >
          {t("settings:backups.create")}
        </Button>
        <Button
          variant="ghost"
          icon={FolderOpen}
          onClick={() => {
            ipc.backup.reveal().catch(onError);
          }}
        >
          {t("settings:backups.reveal")}
        </Button>
      </div>
      {list.length === 0 ? (
        <p className="text-faint text-xs">{t("settings:backups.none")}</p>
      ) : (
        <ul className="border-border divide-border max-h-72 divide-y overflow-auto rounded-md border">
          {list.map((file) => (
            <li key={file.name} className="flex items-center gap-2 px-2 py-1.5">
              <span className="flex min-w-0 flex-1 flex-col">
                <span className="text-sm">{format.dateTime(file.createdAt)}</span>
                <span className="text-faint text-2xs" data-selectable>
                  {format.bytes(file.size)}
                </span>
              </span>
              <Badge>{t(KIND_LABELS[file.kind] ?? "settings:backups.kinds.manual")}</Badge>
              <Button
                size="xs"
                variant="secondary"
                icon={History}
                onClick={() => {
                  setRestoring(file);
                }}
              >
                {t("settings:backups.restore")}
              </Button>
            </li>
          ))}
        </ul>
      )}
      <Switch
        label={t("settings:backups.daily")}
        checked={bool(values["backup.daily"], true)}
        onCheckedChange={(v) => {
          set("backup.daily", v);
        }}
      />
      <Field label={t("settings:backups.keep")}>
        {(props) => (
          <NumberInput
            {...props}
            value={num(values["backup.keep"], 7)}
            min={1}
            max={60}
            onValueChange={(v) => {
              if (v !== null) set("backup.keep", v);
            }}
            className="w-28"
          />
        )}
      </Field>
      <ConfirmDialog
        open={restoring !== null}
        onOpenChange={(open) => {
          if (!open) setRestoring(null);
        }}
        title={t("settings:backups.restoreTitle", {
          date: restoring ? format.dateTime(restoring.createdAt) : "",
        })}
        consequences={[t("settings:backups.restoreRestart"), t("settings:backups.restoreKeep")]}
        confirmLabel={t("settings:backups.restoreConfirm")}
        onConfirm={async () => {
          if (restoring) await ipc.backup.restore(restoring.name).catch(onError);
        }}
      />
    </SettingsSection>
  );
}
