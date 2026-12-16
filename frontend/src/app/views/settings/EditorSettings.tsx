import { useTranslation } from "react-i18next";

import { str, useSettingValues } from "@/app/views/settings/setting-values";
import { SettingsSection } from "@/app/views/settings/SettingsLayout";
import { TextSetting } from "@/app/views/settings/TerminalSettings";
import { useEditors } from "@/features/projects";
import { Field, Select } from "@/shared/ui";

const FIRST_FOUND = "auto";

/** The external editor: default one and custom command line. */
export function EditorSection() {
  const { t } = useTranslation();
  const { values, set } = useSettingValues();
  const editors = useEditors();
  const list = editors.data ?? [];
  const current = str(values["editor.default"]);
  return (
    <SettingsSection
      title={t("settings:editor.title")}
      description={t("settings:editor.description")}
    >
      <Field
        label={t("settings:editor.default")}
        description={list.length === 0 ? t("settings:editor.none") : undefined}
      >
        {({ id }) => (
          <Select
            id={id}
            label={t("settings:editor.default")}
            value={current === "" ? FIRST_FOUND : current}
            onValueChange={(v) => {
              set("editor.default", v === FIRST_FOUND ? "" : v);
            }}
            options={[
              { value: FIRST_FOUND, label: t("settings:editor.firstFound") },
              ...list.map((e) => ({ value: e.id, label: e.name })),
            ]}
            className="w-64"
          />
        )}
      </Field>
      <TextSetting
        key={str(values["editor.customCommand"])}
        label={t("settings:editor.custom")}
        description={t("settings:editor.customDescription")}
        value={str(values["editor.customCommand"])}
        onCommit={(v) => {
          set("editor.customCommand", v);
        }}
      />
    </SettingsSection>
  );
}
