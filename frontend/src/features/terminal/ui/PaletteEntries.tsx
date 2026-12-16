import { useQuery } from "@tanstack/react-query";
import { useLocation } from "@tanstack/react-router";
import { Play } from "lucide-react";
import { useEffect } from "react";

import { commands } from "@/shared/commands";
import { ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";

import { requestRun } from "../commands";

/** The id of the project shown, from the address. */
function projectOfPath(pathname: string): string {
  const m = /^\/projects\/([^/]+)/.exec(pathname);
  return m?.[1] && m[1] !== "git" ? m[1] : "";
}

/** Palette commands: the saved commands of the project shown. */
export function TerminalPaletteEntries() {
  const { pathname } = useLocation();
  const projectId = projectOfPath(pathname);
  const saved = useQuery({
    queryKey: queryKeys.terminal.commands(projectId),
    queryFn: () => ipc.terminal.commands(projectId),
  });
  useEffect(() => {
    const list = [
      ...(saved.data ?? []).map((c) => ({
        id: `terminal.run.${c.id}`,
        titleKey: "commands:terminal.run",
        titleParams: { name: c.name },
        groupKey: "commands:groups.terminal",
        icon: Play,
        keywords: [c.command],
        run: () => {
          void requestRun({ kind: "saved", command: c, projectId, target: "new" });
        },
      })),
    ];
    return commands.registerAll(list);
  }, [saved.data, projectId]);
  return null;
}
