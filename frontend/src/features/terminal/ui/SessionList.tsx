import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { cn, SearchInput } from "@/shared/ui";

import { findLeaf, leaves, sessionsOf } from "../layout";
import { terminalsState, useTerminals } from "../store";

/** Every terminal grouped by project, with search, state and quick switch. */
export function SessionList({ projectTitle }: { projectTitle: (projectId: string) => string }) {
  const { t } = useTranslation();
  const [search, setSearch] = useState("");
  const sessions = useTerminals((s) => s.sessions);
  const tabs = useTerminals((s) => s.tabs);
  const activeTab = useTerminals((s) => s.activeTab);
  const groups = useMemo(() => {
    const needle = search.trim().toLowerCase();
    const map = new Map<string, string[]>();
    for (const tab of tabs) {
      for (const id of sessionsOf(tab.root)) {
        const info = sessions[id];
        if (!info) continue;
        const label = info.title || info.shellKind;
        if (
          needle !== "" &&
          !label.toLowerCase().includes(needle) &&
          !info.dir.toLowerCase().includes(needle)
        )
          continue;
        map.set(info.projectId, [...(map.get(info.projectId) ?? []), id]);
      }
    }
    return [...map.entries()];
  }, [sessions, tabs, search]);
  const select = (sessionId: string) => {
    const tab = useTerminals.getState().tabs.find((x) => sessionsOf(x.root).includes(sessionId));
    if (!tab) return;
    terminalsState.selectTab(tab.id);
    const pane = leaves(tab.root).find((l) => l.sessionId === sessionId);
    if (pane) terminalsState.focusPane(pane.id);
  };
  const activeSession = (() => {
    const tab = tabs.find((x) => x.id === activeTab);
    return tab ? findLeaf(tab.root, tab.activePane)?.sessionId : undefined;
  })();
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="p-2">
        <SearchInput
          value={search}
          onValueChange={setSearch}
          placeholder={t("terminal:list.search")}
          aria-label={t("terminal:list.search")}
        />
      </div>
      <div
        role="listbox"
        aria-label={t("terminal:list.label")}
        className="min-h-0 flex-1 overflow-auto pb-2"
      >
        {groups.length === 0 && (
          <p className="text-faint px-3 text-xs">{t("terminal:list.none")}</p>
        )}
        {groups.map(([projectId, ids]) => (
          <section
            key={projectId}
            aria-label={projectId === "" ? t("terminal:list.noProject") : projectTitle(projectId)}
          >
            <h3 className="text-muted px-3 pt-2 pb-1 text-xs font-semibold">
              {projectId === "" ? t("terminal:list.noProject") : projectTitle(projectId)}
            </h3>
            {ids.map((id) => {
              const info = sessions[id];
              if (!info) return null;
              return (
                <button
                  key={id}
                  type="button"
                  role="option"
                  aria-selected={id === activeSession}
                  onClick={() => {
                    select(id);
                  }}
                  className={cn(
                    "hover:bg-surface-hover flex w-full items-center gap-2 px-3 py-1 text-left text-sm",
                    id === activeSession && "bg-accent/15",
                  )}
                >
                  <span
                    aria-hidden
                    className={cn(
                      "size-2 shrink-0 rounded-full",
                      info.status !== "running"
                        ? "bg-faint"
                        : info.busy
                          ? "bg-accent animate-pulse"
                          : "bg-success",
                    )}
                  />
                  <span className="min-w-0 flex-1 truncate">{info.title || info.shellKind}</span>
                  <span className="text-faint truncate text-xs">
                    {info.status === "exited"
                      ? t("terminal:status.exitedShort", { code: info.exitCode ?? 0 })
                      : info.busy
                        ? info.program
                        : t("terminal:list.idle")}
                  </span>
                </button>
              );
            })}
          </section>
        ))}
      </div>
    </div>
  );
}
