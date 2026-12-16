import { useQuery } from "@tanstack/react-query";
import { FolderGit2, RotateCw, TriangleAlert } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { ipc, type TerminalShell } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  Button,
  ConfirmDialog,
  Icon,
  Select,
  Spinner,
  useAppErrorHandler,
  useErrorMessage,
} from "@/shared/ui";

import { readPreferences, terminalController, useTerminal } from "./controller";
import { useShellLabel } from "./shells";

/** Lines of a multi-line paste shown in its confirmation. */
const PREVIEW_LINES = 5;

function useShells() {
  return useQuery({
    queryKey: queryKeys.terminal.shells(),
    queryFn: ipc.terminal.shells,
    staleTime: Infinity,
  });
}

/** Opens the default shell, or attaches to the terminal left open. */
async function autoStart(shells: TerminalShell[]): Promise<void> {
  if (useTerminal.getState().status !== "idle") return;
  useTerminal.setState({ status: "starting" });
  if (await terminalController.restore()) return;
  const shell =
    shells.find((s) => s.default && s.errorCode === "") ?? shells.find((s) => s.errorCode === "");
  if (shell) await terminalController.start(shell.id);
  else useTerminal.setState({ status: "failed", error: null });
}

function StatusLine() {
  const { t } = useTranslation();
  const errorMessage = useErrorMessage();
  const { status, exitCode, error } = useTerminal();
  let text: string | null = null;
  if (status === "exited") text = t("terminal:status.exited", { code: exitCode ?? 0 });
  else if (status === "lost") text = t("terminal:status.lost");
  else if (status === "failed")
    text = error === null ? t("terminal:status.noShell") : errorMessage(error);
  if (status === "starting") return <Spinner size="sm" label={t("terminal:status.starting")} />;
  if (!text) return null;
  return (
    <span role="status" className="text-muted flex min-w-0 items-center gap-1.5 truncate text-xs">
      {status !== "exited" && <Icon icon={TriangleAlert} size="xs" className="text-warning" />}
      {text}
    </span>
  );
}

function PasteConfirmation() {
  const { t } = useTranslation();
  const pending = useTerminal((state) => state.pendingPaste);
  const lines = (pending ?? "").replace(/[\r\n]+$/, "").split(/\r\n|\r|\n/);
  return (
    <ConfirmDialog
      open={pending !== null}
      onOpenChange={(open) => {
        if (!open) terminalController.cancelPaste();
      }}
      danger={false}
      title={t("terminal:paste.title", { count: lines.length })}
      description={t("terminal:paste.description")}
      consequences={[
        lines.slice(0, PREVIEW_LINES).join("\n") + (lines.length > PREVIEW_LINES ? "\n…" : ""),
      ]}
      confirmLabel={t("terminal:paste.confirm")}
      onConfirm={() => {
        terminalController.confirmPaste();
      }}
    />
  );
}

/**
 * The terminal of the bottom panel. The shell keeps running when the panel
 * is closed; `visible` stops the WebGL rendering meanwhile.
 */
export function TerminalPanel({ visible }: { visible: boolean }) {
  const { t } = useTranslation();
  const host = useRef<HTMLDivElement>(null);
  const shells = useShells();
  const settings = useQuery({ queryKey: queryKeys.settings.all, queryFn: ipc.settings.getAll });
  const session = useTerminal((state) => state.session);
  const status = useTerminal((state) => state.status);
  const project = useTerminal((state) => state.project);
  const onError = useAppErrorHandler();

  useEffect(() => {
    terminalController.setErrorHandler(onError);
  }, [onError]);
  const shellLabel = useShellLabel();
  const [chosen, setChosen] = useState<string | undefined>(undefined);

  useEffect(() => {
    const element = host.current;
    if (!element) return;
    terminalController.mount(element);
    const observer = new ResizeObserver(() => {
      terminalController.fit();
    });
    observer.observe(element);
    // The terminal colours follow the theme of the interface.
    const themeObserver = new MutationObserver(() => {
      terminalController.applyTheme();
    });
    themeObserver.observe(document.documentElement, { attributes: true });
    return () => {
      observer.disconnect();
      themeObserver.disconnect();
      terminalController.unmount();
    };
  }, []);

  useEffect(() => {
    terminalController.setVisible(visible);
    if (visible) terminalController.focus();
  }, [visible]);

  useEffect(() => {
    if (settings.data) terminalController.applyPreferences(readPreferences(settings.data));
  }, [settings.data]);

  // The shell starts the first time the panel is shown, not at launch.
  useEffect(() => {
    if (visible && shells.data) void autoStart(shells.data);
  }, [visible, shells.data]);

  const usable = (shells.data ?? []).filter((s) => s.errorCode === "");
  const selected = chosen ?? session?.shellId ?? usable.find((s) => s.default)?.id;

  return (
    <div className="flex h-full flex-col">
      <div className="border-border flex h-8 shrink-0 items-center gap-2 border-b px-2">
        <Select
          label={t("terminal:shell")}
          value={selected}
          onValueChange={setChosen}
          options={usable.map((shell) => ({ value: shell.id, label: shellLabel(shell) }))}
          className="w-52"
          disabled={usable.length === 0}
        />
        <Button
          size="xs"
          variant="secondary"
          icon={RotateCw}
          disabled={selected === undefined || status === "starting"}
          onClick={() => {
            if (selected) void terminalController.start(selected);
          }}
        >
          {t("terminal:restart")}
        </Button>
        {project && (
          <span
            data-selectable
            title={session?.dir}
            className="text-muted flex min-w-0 items-center gap-1 truncate text-xs"
          >
            <Icon icon={FolderGit2} size="xs" />
            {project.title}
          </span>
        )}
        <StatusLine />
      </div>
      <div
        ref={host}
        data-shortcut-scope="terminal"
        aria-label={t("terminal:label")}
        role="region"
        className="bg-bg min-h-0 flex-1 overflow-hidden py-1 pl-2"
      />
      <PasteConfirmation />
    </div>
  );
}
