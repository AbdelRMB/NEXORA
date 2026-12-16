import { useQuery } from "@tanstack/react-query";
import { useEffect } from "react";

import { ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { useAppErrorHandler } from "@/shared/ui";

import { terminalManager } from "../manager";
import { TerminalWorkspace } from "./TerminalWorkspace";

/**
 * The terminals of the bottom panel. Shells keep running when the panel is
 * closed; the first terminal opens when the panel is first shown.
 */
export function TerminalPanel({ visible }: { visible: boolean }) {
  const onError = useAppErrorHandler();
  const settings = useQuery({ queryKey: queryKeys.settings.all, queryFn: ipc.settings.getAll });
  useEffect(() => {
    terminalManager.setErrorHandler(onError);
  }, [onError]);
  useEffect(() => {
    if (settings.data) terminalManager.applySettings(settings.data);
  }, [settings.data]);
  useEffect(() => {
    // The terminal colours follow the theme of the interface.
    const observer = new MutationObserver(() => {
      terminalManager.applyTheme();
    });
    observer.observe(document.documentElement, { attributes: true });
    return () => {
      observer.disconnect();
    };
  }, []);
  return <TerminalWorkspace surface="panel" visible={visible} autoStart />;
}
