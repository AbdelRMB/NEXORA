import { useState } from "react";
import { useTranslation } from "react-i18next";

import { Tabs, TabsContent } from "@/shared/ui";

import { CommandsPanel, LaunchButtons } from "./CommandsPanel";
import { ProfilesPanel } from "./ProfilesPanel";
import { TerminalWorkspace } from "./TerminalWorkspace";

/** Terminals tab of a project: its terminals, launch buttons, commands and profiles. */
export function ProjectTerminals({ projectId }: { projectId: string }) {
  const { t } = useTranslation();
  const [tab, setTab] = useState<"terminals" | "commands" | "profiles">("terminals");
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-border flex items-center gap-3 border-b px-3 py-1.5">
        <LaunchButtons projectId={projectId} />
      </div>
      <Tabs
        label={t("terminal:project.sections")}
        value={tab}
        onValueChange={setTab}
        items={[
          { value: "terminals", label: t("terminal:project.terminals") },
          { value: "commands", label: t("terminal:project.commands") },
          { value: "profiles", label: t("terminal:project.profiles") },
        ]}
        className="min-h-0 flex-1"
      >
        <TabsContent value="terminals" className="min-h-0 flex-1">
          <TerminalWorkspace surface={`project:${projectId}`} projectId={projectId} />
        </TabsContent>
        <TabsContent value="commands" className="min-h-0 flex-1 overflow-auto p-4">
          <CommandsPanel projectId={projectId} />
        </TabsContent>
        <TabsContent value="profiles" className="min-h-0 flex-1 overflow-auto p-4">
          <ProfilesPanel projectId={projectId} />
        </TabsContent>
      </Tabs>
    </div>
  );
}
