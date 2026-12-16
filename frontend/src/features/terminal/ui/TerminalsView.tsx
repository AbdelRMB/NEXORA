import { SquareTerminal } from "lucide-react";
import { useTranslation } from "react-i18next";

import { useCatalogue } from "@/features/projects";
import { ViewHeader } from "@/shared/ui";

import { SessionList } from "./SessionList";
import { TerminalWorkspace } from "./TerminalWorkspace";

/** Terminals in full screen, with the list of every terminal. */
export function TerminalsView() {
  const { t } = useTranslation();
  const { projects } = useCatalogue();
  const title = (id: string) => projects.find((p) => p.id === id)?.title ?? id;
  return (
    <div className="flex h-full min-h-0 flex-col">
      <ViewHeader
        icon={SquareTerminal}
        title={t("shell:nav.terminals")}
        description={t("terminal:view.description")}
      />
      <div className="flex min-h-0 flex-1">
        <aside className="border-border w-64 shrink-0 border-r">
          <SessionList projectTitle={title} />
        </aside>
        <div className="min-w-0 flex-1">
          <TerminalWorkspace surface="view" />
        </div>
      </div>
    </div>
  );
}
