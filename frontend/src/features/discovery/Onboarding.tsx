import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { FolderPlus, Radar, X } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { useFormat } from "@/shared/i18n/format";
import { ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  Button,
  Checkbox,
  Dialog,
  IconButton,
  RadioGroup,
  Switch,
  useAppErrorHandler,
} from "@/shared/ui";

type Mode = "full_computer" | "selected_roots";

/** Dependency folders shown as examples of what is always skipped. */
const SKIPPED_EXAMPLES = "node_modules, .venv, target, AppData\\Local\\Temp";

function Volumes() {
  const { t } = useTranslation();
  const format = useFormat();
  const queryClient = useQueryClient();
  const onError = useAppErrorHandler();
  const volumes = useQuery({
    queryKey: queryKeys.discovery.volumes(),
    queryFn: ipc.discovery.volumes,
  });
  const toggle = useMutation({
    mutationFn: ({ id, included }: { id: string; included: boolean }) =>
      ipc.discovery.setVolumeIncluded(id, included),
    onError,
    onSettled: () => queryClient.invalidateQueries({ queryKey: queryKeys.discovery.volumes() }),
  });
  const present = (volumes.data ?? []).filter((volume) => volume.present);
  return (
    <fieldset className="flex flex-col gap-1.5">
      <legend className="text-fg mb-1 text-sm font-medium">
        {t("discovery:onboarding.volumes")}
      </legend>
      {present.map((volume) => (
        <Checkbox
          key={volume.id}
          checked={volume.included}
          disabled={toggle.isPending}
          onCheckedChange={(included) => {
            toggle.mutate({ id: volume.id, included });
          }}
          label={t("discovery:onboarding.volume", {
            root: volume.root,
            kind: t(`discovery:volumes.kinds.${volume.kind}`),
            size: format.bytes(volume.total),
          })}
        />
      ))}
    </fieldset>
  );
}

function Folders() {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const onError = useAppErrorHandler();
  const roots = useQuery({ queryKey: queryKeys.discovery.roots(), queryFn: ipc.discovery.roots });
  const refresh = () => queryClient.invalidateQueries({ queryKey: queryKeys.discovery.roots() });
  const add = useMutation({
    mutationFn: async () => {
      const path = await ipc.dialogs.chooseFolder(t("discovery:onboarding.chooseFolder"));
      if (path) await ipc.discovery.addRoot(path);
    },
    onError,
    onSettled: refresh,
  });
  const remove = useMutation({
    mutationFn: (id: string) => ipc.discovery.removeRoot(id),
    onError,
    onSettled: refresh,
  });
  return (
    <fieldset className="flex flex-col gap-1.5">
      <legend className="text-fg mb-1 text-sm font-medium">
        {t("discovery:onboarding.folders")}
      </legend>
      {(roots.data ?? []).length === 0 && (
        <p className="text-faint text-xs">{t("discovery:onboarding.noFolder")}</p>
      )}
      <ul className="flex flex-col gap-1">
        {(roots.data ?? []).map((root) => (
          <li key={root.id} className="flex items-center gap-2">
            <span className="min-w-0 flex-1 truncate font-mono text-xs">{root.path}</span>
            <IconButton
              icon={X}
              size="xs"
              label={t("discovery:onboarding.removeFolder", { path: root.path })}
              onClick={() => {
                remove.mutate(root.id);
              }}
            />
          </li>
        ))}
      </ul>
      <div>
        <Button
          icon={FolderPlus}
          size="sm"
          variant="secondary"
          loading={add.isPending}
          onClick={() => {
            add.mutate();
          }}
        >
          {t("discovery:onboarding.addFolder")}
        </Button>
      </div>
    </fieldset>
  );
}

/**
 * First-run assistant: explains the scan, lets the user choose what to
 * scan, then starts it in the background.
 */
export function DiscoveryOnboarding() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const onError = useAppErrorHandler();
  const settings = useQuery({ queryKey: queryKeys.settings.all, queryFn: ipc.settings.getAll });
  const [dismissed, setDismissed] = useState(false);
  const [mode, setMode] = useState<Mode | null>(null);
  const [nonGit, setNonGit] = useState<boolean | null>(null);
  const [nested, setNested] = useState<boolean | null>(null);

  const values = settings.data ?? {};
  const currentMode = mode ?? (values["discovery.mode"] as Mode | undefined) ?? "full_computer";
  const currentNonGit = nonGit ?? (values["discovery.detectNonGit"] as boolean | undefined) ?? true;
  const currentNested =
    nested ?? (values["discovery.nestedRepositories"] as boolean | undefined) ?? false;

  const finish = useMutation({
    mutationFn: async (start: boolean) => {
      await ipc.settings.set({
        "discovery.mode": currentMode,
        "discovery.detectNonGit": currentNonGit,
        "discovery.nestedRepositories": currentNested,
        "discovery.onboarded": true,
      });
      if (start) {
        await ipc.discovery.start();
        await navigate({ to: "/projects/discovery" });
      }
    },
    onError,
    onSuccess: () => {
      setDismissed(true);
    },
    onSettled: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: queryKeys.settings.all }),
        queryClient.invalidateQueries({ queryKey: queryKeys.discovery.all }),
      ]),
  });

  const open = settings.isSuccess && values["discovery.onboarded"] === false && !dismissed;
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) finish.mutate(false);
      }}
      size="lg"
      title={t("discovery:onboarding.title")}
      description={t("discovery:onboarding.intro")}
      footer={
        <>
          <Button
            variant="ghost"
            disabled={finish.isPending}
            onClick={() => {
              finish.mutate(false);
            }}
          >
            {t("discovery:onboarding.later")}
          </Button>
          <Button
            variant="primary"
            icon={Radar}
            loading={finish.isPending}
            onClick={() => {
              finish.mutate(true);
            }}
          >
            {t("discovery:onboarding.start")}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <RadioGroup
          label={t("discovery:onboarding.mode")}
          value={currentMode}
          onValueChange={setMode}
          options={[
            { value: "full_computer", label: t("discovery:onboarding.modes.full") },
            { value: "selected_roots", label: t("discovery:onboarding.modes.selected") },
          ]}
        />
        {currentMode === "full_computer" ? <Volumes /> : <Folders />}
        <p className="text-muted text-xs">
          {t("discovery:onboarding.skipped", { examples: SKIPPED_EXAMPLES })}
        </p>
        <div className="flex flex-col gap-2">
          <Switch
            checked={currentNonGit}
            onCheckedChange={setNonGit}
            label={t("discovery:onboarding.nonGit")}
            description={t("discovery:onboarding.nonGitHint")}
          />
          <Switch
            checked={currentNested}
            onCheckedChange={setNested}
            label={t("discovery:onboarding.nested")}
          />
        </div>
        <p className="text-faint text-xs">{t("discovery:onboarding.background")}</p>
      </div>
    </Dialog>
  );
}
