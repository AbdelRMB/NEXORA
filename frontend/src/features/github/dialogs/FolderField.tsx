import { FolderOpen } from "lucide-react";
import { useTranslation } from "react-i18next";

import { ipc } from "@/shared/lib/ipc";
import { Button, Field } from "@/shared/ui";

/** A folder chosen with the system picker. */
export function FolderField({
  value,
  onChange,
  label,
}: {
  value: string;
  onChange: (path: string) => void;
  label: string;
}) {
  const { t } = useTranslation();
  return (
    <Field label={label}>
      {({ id }) => (
        <div className="flex items-center gap-2">
          <output
            id={id}
            className="border-border min-w-0 flex-1 truncate rounded-md border px-2 py-1 font-mono text-xs"
            title={value}
            data-selectable
          >
            {value || t("github:dialogs.noFolder")}
          </output>
          <Button
            size="sm"
            variant="secondary"
            icon={FolderOpen}
            onClick={() => {
              void ipc.dialogs.chooseFolder(label).then((path) => {
                if (path) onChange(path);
              });
            }}
          >
            {t("github:dialogs.choose")}
          </Button>
        </div>
      )}
    </Field>
  );
}
