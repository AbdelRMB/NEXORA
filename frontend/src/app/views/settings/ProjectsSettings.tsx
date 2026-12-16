import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FolderPlus, FolderSearch, RotateCcw, Trash2 } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { bool, num, str, useSettingValues } from "@/app/views/settings/setting-values";
import { SettingsSection } from "@/app/views/settings/SettingsLayout";
import { ExclusionsEditor, HiddenProjects } from "@/features/discovery";
import { TagsManager } from "@/features/projects";
import { useFormat } from "@/shared/i18n/format";
import { ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  Badge,
  Button,
  ConfirmDialog,
  Field,
  IconButton,
  NumberInput,
  SegmentedControl,
  Switch,
  useAppErrorHandler,
} from "@/shared/ui";

/** Settings of the discovery, reset together. */
const DISCOVERY_KEYS = [
  "discovery.mode",
  "discovery.nestedRepositories",
  "discovery.followSymlinks",
  "discovery.includeBare",
  "discovery.concurrency",
  "discovery.maxDepth",
  "discovery.verifyInterval",
  "discovery.watchLimit",
  "discovery.rescanInterval",
  "discovery.rescanWhenIdle",
  "discovery.rescanOnPower",
  "discovery.pauseOnBattery",
  "discovery.throttleWhenBusy",
  "discovery.submodulesAsProjects",
];

/** Button that searches one drive or folder now. */
function ScanNow({ path }: { path: string }) {
  const { t } = useTranslation();
  const onError = useAppErrorHandler();
  const queryClient = useQueryClient();
  const scan = useMutation({
    mutationFn: () => ipc.discovery.scanFolder(path),
    onError,
    onSettled: () => queryClient.invalidateQueries({ queryKey: queryKeys.discovery.all }),
  });
  return (
    <IconButton
      icon={FolderSearch}
      size="xs"
      label={t("discovery:settings.scanNow", { path })}
      disabled={scan.isPending}
      onClick={() => {
        scan.mutate();
      }}
    />
  );
}

function Roots() {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const onError = useAppErrorHandler();
  const roots = useQuery({ queryKey: queryKeys.discovery.roots(), queryFn: ipc.discovery.roots });
  const invalidate = () => queryClient.invalidateQueries({ queryKey: queryKeys.discovery.roots() });
  const add = useMutation({ mutationFn: ipc.discovery.addRoot, onError, onSettled: invalidate });
  const remove = useMutation({
    mutationFn: ipc.discovery.removeRoot,
    onError,
    onSettled: invalidate,
  });
  return (
    <div className="flex flex-col gap-2">
      {(roots.data ?? []).length === 0 ? (
        <p className="text-faint text-xs">{t("discovery:settings.noRoots")}</p>
      ) : (
        <ul className="border-border divide-border divide-y rounded-md border">
          {(roots.data ?? []).map((root) => (
            <li key={root.id} className="flex items-center gap-2 px-2 py-1">
              <span data-selectable className="min-w-0 flex-1 truncate font-mono text-xs">
                {root.path}
              </span>
              <ScanNow path={root.path} />
              <IconButton
                icon={Trash2}
                size="xs"
                label={t("discovery:settings.removeRoot", { path: root.path })}
                onClick={() => {
                  remove.mutate(root.id);
                }}
              />
            </li>
          ))}
        </ul>
      )}
      <Button
        size="xs"
        variant="secondary"
        icon={FolderPlus}
        className="self-start"
        onClick={() => {
          void ipc.dialogs.chooseFolder(t("discovery:settings.addRoot")).then((folder) => {
            if (folder) add.mutate(folder);
          });
        }}
      >
        {t("discovery:settings.addRoot")}
      </Button>
    </div>
  );
}

function Volumes() {
  const { t } = useTranslation();
  const format = useFormat();
  const queryClient = useQueryClient();
  const onError = useAppErrorHandler();
  const volumes = useQuery({
    queryKey: queryKeys.discovery.volumes(),
    queryFn: ipc.discovery.volumes,
  });
  const include = useMutation({
    mutationFn: ({ id, included }: { id: string; included: boolean }) =>
      ipc.discovery.setVolumeIncluded(id, included),
    onError,
    onSettled: () => queryClient.invalidateQueries({ queryKey: queryKeys.discovery.volumes() }),
  });
  return (
    <ul className="flex flex-col gap-2">
      {(volumes.data ?? []).map((v) => (
        <li key={v.id} className="flex items-center gap-2">
          <div className="min-w-0 flex-1">
            <Switch
              label={
                <span className="flex items-center gap-2">
                  <span data-selectable className="font-mono text-xs">
                    {v.root}
                  </span>
                  {v.label && <span data-selectable>{v.label}</span>}
                  <Badge tone={v.kind === "fixed" ? "neutral" : "info"}>
                    {t(`discovery:volumes.${v.kind}`)}
                  </Badge>
                  {!v.present && <Badge tone="warning">{t("discovery:volumes.absent")}</Badge>}
                </span>
              }
              description={t("discovery:volumes.space", {
                free: format.bytes(v.free),
                total: format.bytes(v.total),
              })}
              checked={v.included}
              onCheckedChange={(included) => {
                include.mutate({ id: v.id, included });
              }}
            />
          </div>
          {v.present && <ScanNow path={v.root} />}
        </li>
      ))}
    </ul>
  );
}

function NumberSetting({
  label,
  description,
  value,
  min,
  max,
  onChange,
}: {
  label: string;
  description?: string;
  value: number;
  min: number;
  max: number;
  onChange: (value: number) => void;
}) {
  return (
    <Field label={label} {...(description ? { description } : {})}>
      {(props) => (
        <NumberInput
          {...props}
          value={value}
          min={min}
          max={max}
          onValueChange={(v) => {
            if (v !== null) onChange(v);
          }}
          className="w-28"
        />
      )}
    </Field>
  );
}

export function ProjectsSettings() {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const { values, set } = useSettingValues();
  const [confirmReset, setConfirmReset] = useState(false);
  const mode = str(values["discovery.mode"]) || "full_computer";

  return (
    <>
      <SettingsSection
        title={t("discovery:settings.search")}
        description={t("discovery:settings.searchDescription")}
      >
        <SegmentedControl
          label={t("discovery:settings.mode")}
          value={mode}
          onValueChange={(v) => {
            set("discovery.mode", v);
          }}
          options={[
            { value: "full_computer", label: t("discovery:settings.modes.full_computer") },
            { value: "selected_roots", label: t("discovery:settings.modes.selected_roots") },
          ]}
        />
        {mode === "selected_roots" ? <Roots /> : <Volumes />}
      </SettingsSection>

      <SettingsSection
        title={t("discovery:settings.exclusions")}
        description={t("discovery:settings.exclusionsDescription")}
      >
        <ExclusionsEditor />
      </SettingsSection>

      <SettingsSection
        title={t("discovery:tags.title")}
        description={t("discovery:tags.description")}
      >
        <TagsManager />
      </SettingsSection>

      <SettingsSection
        title={t("discovery:settings.hidden")}
        description={t("discovery:settings.hiddenDescription")}
      >
        <HiddenProjects />
      </SettingsSection>

      <SettingsSection
        title={t("discovery:settings.background")}
        description={t("discovery:settings.backgroundDescription")}
      >
        <NumberSetting
          label={t("discovery:settings.verifyInterval")}
          description={t("discovery:settings.verifyIntervalDescription")}
          value={num(values["discovery.verifyInterval"], 15)}
          min={0}
          max={1440}
          onChange={(v) => {
            set("discovery.verifyInterval", v);
          }}
        />
        <NumberSetting
          label={t("discovery:settings.watchLimit")}
          description={t("discovery:settings.watchLimitDescription")}
          value={num(values["discovery.watchLimit"], 100)}
          min={0}
          max={1000}
          onChange={(v) => {
            set("discovery.watchLimit", v);
          }}
        />
        <NumberSetting
          label={t("discovery:settings.rescanInterval")}
          description={t("discovery:settings.rescanIntervalDescription")}
          value={num(values["discovery.rescanInterval"], 24)}
          min={0}
          max={168}
          onChange={(v) => {
            set("discovery.rescanInterval", v);
          }}
        />
        <Switch
          label={t("discovery:settings.rescanWhenIdle")}
          checked={bool(values["discovery.rescanWhenIdle"], true)}
          onCheckedChange={(v) => {
            set("discovery.rescanWhenIdle", v);
          }}
        />
        <Switch
          label={t("discovery:settings.rescanOnPower")}
          checked={bool(values["discovery.rescanOnPower"], true)}
          onCheckedChange={(v) => {
            set("discovery.rescanOnPower", v);
          }}
        />
        <Switch
          label={t("discovery:settings.pauseOnBattery")}
          checked={bool(values["discovery.pauseOnBattery"], true)}
          onCheckedChange={(v) => {
            set("discovery.pauseOnBattery", v);
          }}
        />
        <Switch
          label={t("discovery:settings.throttleWhenBusy")}
          description={t("discovery:settings.throttleWhenBusyDescription")}
          checked={bool(values["discovery.throttleWhenBusy"], true)}
          onCheckedChange={(v) => {
            set("discovery.throttleWhenBusy", v);
          }}
        />
      </SettingsSection>

      <SettingsSection title={t("discovery:settings.options")}>
        <Switch
          label={t("discovery:settings.nested")}
          description={t("discovery:settings.nestedDescription")}
          checked={bool(values["discovery.nestedRepositories"], false)}
          onCheckedChange={(v) => {
            set("discovery.nestedRepositories", v);
          }}
        />
        <Switch
          label={t("discovery:settings.followSymlinks")}
          description={t("discovery:settings.followSymlinksDescription")}
          checked={bool(values["discovery.followSymlinks"], false)}
          onCheckedChange={(v) => {
            set("discovery.followSymlinks", v);
          }}
        />
        <Switch
          label={t("discovery:settings.submodulesAsProjects")}
          description={t("discovery:settings.submodulesAsProjectsDescription")}
          checked={bool(values["discovery.submodulesAsProjects"], false)}
          onCheckedChange={(v) => {
            set("discovery.submodulesAsProjects", v);
          }}
        />
        <Switch
          label={t("discovery:settings.includeBare")}
          checked={bool(values["discovery.includeBare"], false)}
          onCheckedChange={(v) => {
            set("discovery.includeBare", v);
          }}
        />
        <NumberSetting
          label={t("discovery:settings.concurrency")}
          description={t("discovery:settings.concurrencyDescription")}
          value={num(values["discovery.concurrency"], 0)}
          min={0}
          max={16}
          onChange={(v) => {
            set("discovery.concurrency", v);
          }}
        />
        <NumberSetting
          label={t("discovery:settings.maxDepth")}
          value={num(values["discovery.maxDepth"], 64)}
          min={1}
          max={64}
          onChange={(v) => {
            set("discovery.maxDepth", v);
          }}
        />
        <Button
          variant="secondary"
          icon={RotateCcw}
          className="self-start"
          onClick={() => {
            setConfirmReset(true);
          }}
        >
          {t("discovery:settings.reset")}
        </Button>
        <ConfirmDialog
          open={confirmReset}
          onOpenChange={setConfirmReset}
          danger={false}
          title={t("discovery:settings.resetTitle")}
          description={t("discovery:settings.resetDescription")}
          confirmLabel={t("discovery:settings.reset")}
          onConfirm={async () => {
            await ipc.settings.reset(DISCOVERY_KEYS);
            await queryClient.invalidateQueries({ queryKey: queryKeys.settings.all });
          }}
        />
      </SettingsSection>
    </>
  );
}
