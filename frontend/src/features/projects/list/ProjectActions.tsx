import { MoreHorizontal } from "lucide-react";
import { useTranslation } from "react-i18next";

import type { ProjectSummary } from "@/shared/lib/ipc";
import { DropdownMenu, IconButton } from "@/shared/ui";

import { useProjectMenu } from "../actions/menu";

/** "⋯" menu of a project (the same as its right-click menu). */
export function ProjectActions({ project }: { project: ProjectSummary }) {
  const { t } = useTranslation();
  const menu = useProjectMenu();
  return (
    // Clicks in the menu must not select or open the row.
    <span
      role="presentation"
      onClick={(event) => {
        event.stopPropagation();
      }}
      onDoubleClick={(event) => {
        event.stopPropagation();
      }}
    >
      <DropdownMenu
        align="end"
        trigger={
          <IconButton
            icon={MoreHorizontal}
            size="xs"
            label={t("projects:actions", { name: project.title })}
          />
        }
        items={menu([project])}
      />
    </span>
  );
}
