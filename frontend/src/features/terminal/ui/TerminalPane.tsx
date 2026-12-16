import { RotateCw, TriangleAlert } from "lucide-react";
import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";

import { Button, cn, Icon } from "@/shared/ui";

import { terminalManager } from "../manager";
import { terminalsState, useTerminals } from "../store";
import { SearchBar } from "./SearchBar";

/** One terminal on screen: its xterm.js instance, mounted in this pane. */
export function TerminalPane({
  sessionId,
  paneId,
  active,
  split,
}: {
  sessionId: string;
  paneId: string;
  active: boolean;
  split: boolean;
}) {
  const { t } = useTranslation();
  const host = useRef<HTMLDivElement>(null);
  const info = useTerminals((s) => s.sessions[sessionId]);
  const searching = useTerminals((s) => s.searching === sessionId);

  useEffect(() => {
    const element = host.current;
    const inst = terminalManager.instance(sessionId);
    if (!element || !inst) return;
    inst.mount(element);
    const observer = new ResizeObserver(() => {
      inst.fit();
    });
    observer.observe(element);
    return () => {
      observer.disconnect();
      inst.unmount();
    };
  }, [sessionId]);

  useEffect(() => {
    if (active) terminalManager.instance(sessionId)?.focus();
  }, [active, sessionId]);

  if (!info) return null;
  return (
    <div
      className={cn(
        "relative flex h-full min-h-0 flex-col",
        split && active && "outline-accent outline-1 -outline-offset-1 outline",
      )}
      onMouseDown={() => {
        terminalsState.focusPane(paneId);
      }}
    >
      {searching && <SearchBar sessionId={sessionId} />}
      <div
        ref={host}
        data-shortcut-scope="terminal"
        role="region"
        aria-label={t("terminal:paneLabel", { title: info.title || info.shellKind })}
        className="bg-bg min-h-0 flex-1 overflow-hidden py-1 pl-2"
      />
      {info.status !== "running" && (
        <div
          role="status"
          className="border-border bg-bg-subtle flex items-center gap-2 border-t px-2 py-1 text-xs"
        >
          {info.status === "lost" && (
            <Icon icon={TriangleAlert} size="xs" className="text-warning" />
          )}
          <span className="text-muted flex-1">
            {info.status === "exited"
              ? t("terminal:status.exited", { code: info.exitCode ?? 0 })
              : t("terminal:status.lost")}
          </span>
          <Button
            size="xs"
            variant="secondary"
            icon={RotateCw}
            onClick={() => {
              void terminalManager.restart(sessionId);
            }}
          >
            {t("terminal:restart")}
          </Button>
        </div>
      )}
    </div>
  );
}
