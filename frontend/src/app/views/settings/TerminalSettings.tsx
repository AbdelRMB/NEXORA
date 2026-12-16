import { useQuery, useQueryClient } from "@tanstack/react-query";
import { RefreshCw } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { bool, num, str, useSettingValues } from "@/app/views/settings/setting-values";
import { SettingsSection } from "@/app/views/settings/SettingsLayout";
import { useShellLabel } from "@/features/terminal";
import { ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  Field,
  IconButton,
  Input,
  NumberInput,
  Select,
  Switch,
  useErrorMessage,
} from "@/shared/ui";

const AUTO_SHELL = "@auto";

/**
 * A text setting saved when the field loses the focus or on Enter. Give it
 * key={value} so that a value changed elsewhere resets the draft.
 */
export function TextSetting({
  label,
  description,
  value,
  onCommit,
  placeholder,
}: {
  label: string;
  description?: string;
  value: string;
  onCommit: (value: string) => void;
  placeholder?: string;
}) {
  const [draft, setDraft] = useState(value);
  const commit = () => {
    if (draft !== value) onCommit(draft.trim());
  };
  return (
    <Field label={label} {...(description ? { description } : {})}>
      {(props) => (
        <Input
          {...props}
          value={draft}
          spellCheck={false}
          {...(placeholder ? { placeholder } : {})}
          onChange={(event) => {
            setDraft(event.target.value);
          }}
          onBlur={commit}
          onKeyDown={(event) => {
            if (event.key === "Enter") commit();
          }}
          className="font-mono text-xs"
        />
      )}
    </Field>
  );
}

export function TerminalSettings() {
  const { t } = useTranslation();
  const errorMessage = useErrorMessage();
  const { values, set } = useSettingValues();
  const shellLabel = useShellLabel();
  const queryClient = useQueryClient();
  const shells = useQuery({ queryKey: queryKeys.terminal.shells(), queryFn: ipc.terminal.shells });
  const usable = (shells.data ?? []).filter((s) => s.errorCode === "");
  const custom = shells.data?.find((s) => s.kind === "custom");
  const customError =
    custom && custom.errorCode !== ""
      ? errorMessage({ code: custom.errorCode, params: { path: custom.path, field: "args" } })
      : undefined;

  return (
    <>
      <SettingsSection
        title={t("settings:terminal.shells")}
        description={t("settings:terminal.shellsDescription")}
      >
        <Field
          label={t("settings:terminal.defaultShell")}
          description={t("settings:terminal.defaultShellDescription")}
        >
          {({ id }) => (
            <div className="flex items-center gap-2">
              <Select
                id={id}
                label={t("settings:terminal.defaultShell")}
                value={str(values["terminal.defaultShell"]) || AUTO_SHELL}
                onValueChange={(v) => {
                  set("terminal.defaultShell", v === AUTO_SHELL ? "" : v);
                }}
                options={[
                  { value: AUTO_SHELL, label: t("settings:terminal.defaultShellAuto") },
                  ...usable.map((s) => ({ value: s.id, label: shellLabel(s) })),
                ]}
                className="w-64"
              />
              <IconButton
                size="sm"
                icon={RefreshCw}
                label={t("settings:terminal.refreshShells")}
                onClick={() =>
                  void queryClient.invalidateQueries({ queryKey: queryKeys.terminal.shells() })
                }
              />
            </div>
          )}
        </Field>
        <TextSetting
          label={t("settings:terminal.customPath")}
          description={
            customError
              ? t("settings:terminal.customError", { error: customError })
              : t("settings:terminal.customPathDescription")
          }
          key={str(values["terminal.customShellPath"])}
          value={str(values["terminal.customShellPath"])}
          onCommit={(v) => {
            set("terminal.customShellPath", v);
          }}
        />
        <TextSetting
          label={t("settings:terminal.customArgs")}
          key={str(values["terminal.customShellArgs"])}
          value={str(values["terminal.customShellArgs"])}
          onCommit={(v) => {
            set("terminal.customShellArgs", v);
          }}
        />
      </SettingsSection>
      <SettingsSection title={t("settings:terminal.appearance")}>
        <TextSetting
          label={t("settings:terminal.fontFamily")}
          description={t("settings:terminal.fontFamilyDescription")}
          key={str(values["terminal.fontFamily"])}
          value={str(values["terminal.fontFamily"])}
          onCommit={(v) => {
            set("terminal.fontFamily", v);
          }}
        />
        <div className="flex gap-4">
          <Field label={t("settings:terminal.fontSize")}>
            {(props) => (
              <NumberInput
                {...props}
                value={num(values["terminal.fontSize"], 13)}
                min={8}
                max={32}
                onValueChange={(v) => {
                  set("terminal.fontSize", v);
                }}
                className="w-24"
              />
            )}
          </Field>
          <Field label={t("settings:terminal.lineHeight")}>
            {(props) => (
              <NumberInput
                {...props}
                value={num(values["terminal.lineHeight"], 120)}
                min={100}
                max={200}
                step={5}
                onValueChange={(v) => {
                  set("terminal.lineHeight", v);
                }}
                className="w-24"
              />
            )}
          </Field>
          <Field label={t("settings:terminal.cursorStyle")}>
            {({ id }) => (
              <Select
                id={id}
                label={t("settings:terminal.cursorStyle")}
                value={str(values["terminal.cursorStyle"]) || "block"}
                onValueChange={(v) => {
                  set("terminal.cursorStyle", v);
                }}
                options={[
                  { value: "block", label: t("settings:terminal.cursorBlock") },
                  { value: "bar", label: t("settings:terminal.cursorBar") },
                  { value: "underline", label: t("settings:terminal.cursorUnderline") },
                ]}
                className="w-36"
              />
            )}
          </Field>
        </div>
        <Switch
          label={t("settings:terminal.cursorBlink")}
          checked={bool(values["terminal.cursorBlink"], true)}
          onCheckedChange={(v) => {
            set("terminal.cursorBlink", v);
          }}
        />
      </SettingsSection>
      <SettingsSection title={t("settings:terminal.sessions")}>
        <div className="flex gap-4">
          <Field
            label={t("settings:terminal.maxSessions")}
            description={t("settings:terminal.maxSessionsDescription")}
          >
            {(props) => (
              <NumberInput
                {...props}
                value={num(values["terminal.maxSessions"], 50)}
                min={1}
                max={100}
                onValueChange={(v) => {
                  set("terminal.maxSessions", v);
                }}
                className="w-24"
              />
            )}
          </Field>
          <Field
            label={t("settings:terminal.scrollback")}
            description={t("settings:terminal.scrollbackDescription")}
          >
            {(props) => (
              <NumberInput
                {...props}
                value={num(values["terminal.scrollbackMB"], 2)}
                min={1}
                max={16}
                onValueChange={(v) => {
                  set("terminal.scrollbackMB", v);
                }}
                className="w-24"
              />
            )}
          </Field>
        </div>
        <Switch
          label={t("settings:terminal.restore")}
          description={t("settings:terminal.restoreDescription")}
          checked={bool(values["terminal.restore"], true)}
          onCheckedChange={(v) => {
            set("terminal.restore", v);
          }}
        />
        <Switch
          label={t("settings:terminal.restoreContent")}
          description={t("settings:terminal.restoreContentDescription")}
          checked={bool(values["terminal.restoreContent"], true)}
          disabled={!bool(values["terminal.restore"], true)}
          onCheckedChange={(v) => {
            set("terminal.restoreContent", v);
          }}
        />
        <Switch
          label={t("settings:terminal.runStartupOnRestore")}
          description={t("settings:terminal.runStartupOnRestoreDescription")}
          checked={bool(values["terminal.runStartupOnRestore"], false)}
          disabled={!bool(values["terminal.restore"], true)}
          onCheckedChange={(v) => {
            set("terminal.runStartupOnRestore", v);
          }}
        />
      </SettingsSection>
      <SettingsSection title={t("settings:terminal.behaviour")}>
        <Switch
          label={t("settings:terminal.copyOnSelect")}
          checked={bool(values["terminal.copyOnSelect"], false)}
          onCheckedChange={(v) => {
            set("terminal.copyOnSelect", v);
          }}
        />
        <Field label={t("settings:terminal.rightClick")}>
          {({ id }) => (
            <Select
              id={id}
              label={t("settings:terminal.rightClick")}
              value={str(values["terminal.rightClick"]) || "copyPaste"}
              onValueChange={(v) => {
                set("terminal.rightClick", v);
              }}
              options={[
                { value: "copyPaste", label: t("settings:terminal.rightClickCopyPaste") },
                { value: "paste", label: t("settings:terminal.rightClickPaste") },
                { value: "none", label: t("settings:terminal.rightClickNone") },
              ]}
              className="w-64"
            />
          )}
        </Field>
        <Switch
          label={t("settings:terminal.warnPaste")}
          description={t("settings:terminal.warnPasteDescription")}
          checked={bool(values["terminal.warnMultilinePaste"], true)}
          onCheckedChange={(v) => {
            set("terminal.warnMultilinePaste", v);
          }}
        />
      </SettingsSection>
    </>
  );
}
