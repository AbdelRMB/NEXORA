import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { SettingsSection } from "@/app/views/settings/SettingsLayout";
import { ipc, type SettingValues } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  Field,
  Input,
  NumberInput,
  Select,
  Switch,
  useAppErrorHandler,
  useErrorMessage,
} from "@/shared/ui";

function useSettingValues() {
  const queryClient = useQueryClient();
  const onError = useAppErrorHandler();
  const query = useQuery({ queryKey: queryKeys.settings.all, queryFn: ipc.settings.getAll });
  const mutation = useMutation({
    mutationFn: (values: SettingValues) => ipc.settings.set(values),
    onError,
    onSettled: () => queryClient.invalidateQueries({ queryKey: queryKeys.settings.all }),
  });
  return {
    values: query.data ?? {},
    set: (key: string, value: unknown) => {
      mutation.mutate({ [key]: value });
    },
  };
}

/**
 * A text setting saved when the field loses the focus or on Enter. Give it
 * key={value} so that a value changed elsewhere resets the draft.
 */
function TextSetting({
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

const str = (v: unknown) => (typeof v === "string" ? v : "");
const num = (v: unknown, fallback: number) => (typeof v === "number" ? v : fallback);
const bool = (v: unknown, fallback: boolean) => (typeof v === "boolean" ? v : fallback);

export function TerminalSettings() {
  const { t } = useTranslation();
  const errorMessage = useErrorMessage();
  const { values, set } = useSettingValues();
  const shells = useQuery({ queryKey: queryKeys.terminal.shells(), queryFn: ipc.terminal.shells });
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
