import { Columns2, Copy, Rows2, X } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { cn, ContextMenu, type MenuEntry, Tooltip } from "@/shared/ui";

import { sessionsOf } from "../layout";
import { terminalManager } from "../manager";
import { type SessionInfo, type Tab, terminalsState, useTerminals } from "../store";

const DRAG = "application/x-nexora-terminal-tab";

function TabLabel({
  tab,
  sessions,
  active,
}: {
  tab: Tab;
  sessions: Record<string, SessionInfo>;
  active: boolean;
}) {
  const { t } = useTranslation();
  const ids = sessionsOf(tab.root);
  const first = sessions[ids[0] ?? ""];
  const [editing, setEditing] = useState(false);
  const [value, setValue] = useState("");
  const title = first
    ? first.title ||
      t(`terminal:shells.${first.shellKind}`, {
        defaultValue: first.shellKind,
        version: "",
        distro: "",
      })
    : "";
  const busy = ids.some((id) => sessions[id]?.busy);
  const program = ids.map((id) => sessions[id]?.program).find(Boolean) ?? "";
  const unread = !active && ids.some((id) => sessions[id]?.unread);
  const exited = first?.status === "exited";
  if (editing && first) {
    return (
      <input
        autoFocus
        aria-label={t("terminal:tabs.rename")}
        value={value}
        maxLength={80}
        onChange={(event) => {
          setValue(event.target.value);
        }}
        onBlur={() => {
          setEditing(false);
        }}
        onKeyDown={(event) => {
          event.stopPropagation();
          if (event.key === "Enter") {
            void terminalManager.rename(first.id, value);
            setEditing(false);
          } else if (event.key === "Escape") setEditing(false);
        }}
        className="border-border bg-bg h-6 w-32 rounded border px-1 text-sm outline-none"
      />
    );
  }
  return (
    <span
      className="flex min-w-0 items-center gap-1.5"
      onDoubleClick={() => {
        setValue(first?.title ?? "");
        setEditing(true);
      }}
    >
      <span className="max-w-40 truncate">{title}</span>
      {ids.length > 1 && <span className="text-faint text-xs">+{ids.length - 1}</span>}
      {busy && (
        <Tooltip content={t("terminal:tabs.busy", { program })}>
          <span
            role="img"
            aria-label={t("terminal:tabs.busy", { program })}
            className="bg-accent size-1.5 animate-pulse rounded-full"
          />
        </Tooltip>
      )}
      {exited && (
        <span
          className={cn(
            "rounded px-1 text-[10px]",
            first.exitCode === 0 ? "bg-success/20 text-success" : "bg-danger/20 text-danger",
          )}
        >
          {first.exitCode ?? 0}
        </span>
      )}
      {unread && (
        <span
          role="img"
          aria-label={t("terminal:tabs.unread")}
          className="bg-info size-1.5 rounded-full"
        />
      )}
    </span>
  );
}

/** Terminal tabs: select, rename (double click), close, drag to reorder, menu. */
export function TabStrip({ tabs, activeTab }: { tabs: Tab[]; activeTab: string | null }) {
  const { t } = useTranslation();
  const sessions = useTerminals((s) => s.sessions);
  const menu = (tab: Tab): MenuEntry[] => {
    const first = sessionsOf(tab.root)[0] ?? "";
    return [
      {
        kind: "item",
        id: "duplicate",
        icon: Copy,
        label: t("terminal:tabs.duplicate"),
        onSelect: () => void terminalManager.duplicate(first),
      },
      {
        kind: "item",
        id: "right",
        icon: Columns2,
        label: t("terminal:tabs.splitRight"),
        onSelect: () => {
          terminalsState.selectTab(tab.id);
          void terminalManager.split("row");
        },
      },
      {
        kind: "item",
        id: "down",
        icon: Rows2,
        label: t("terminal:tabs.splitDown"),
        onSelect: () => {
          terminalsState.selectTab(tab.id);
          void terminalManager.split("column");
        },
      },
      { kind: "separator", id: "s" },
      {
        kind: "item",
        id: "close",
        icon: X,
        label: t("terminal:tabs.close"),
        onSelect: () => void terminalManager.closeTab(tab.id),
      },
    ];
  };
  return (
    <div
      role="tablist"
      aria-label={t("terminal:tabs.label")}
      className="flex min-w-0 items-center overflow-x-auto [scrollbar-width:thin]"
    >
      {tabs.map((tab) => {
        const active = tab.id === activeTab;
        return (
          <ContextMenu key={tab.id} items={menu(tab)}>
            <div
              role="tab"
              aria-selected={active}
              tabIndex={active ? 0 : -1}
              draggable
              onDragStart={(event) => {
                event.dataTransfer.setData(DRAG, tab.id);
              }}
              onDragOver={(event) => {
                if (event.dataTransfer.types.includes(DRAG)) event.preventDefault();
              }}
              onDrop={(event) => {
                const from = event.dataTransfer.getData(DRAG);
                if (!from || from === tab.id) return;
                const ids = useTerminals
                  .getState()
                  .tabs.map((x) => x.id)
                  .filter((id) => id !== from);
                ids.splice(ids.indexOf(tab.id), 0, from);
                terminalsState.reorderTabs(ids);
              }}
              onClick={() => {
                terminalsState.selectTab(tab.id);
              }}
              onAuxClick={(event) => {
                if (event.button === 1) void terminalManager.closeTab(tab.id);
              }}
              onKeyDown={(event) => {
                if (event.key === "Delete") void terminalManager.closeTab(tab.id);
              }}
              className={cn(
                "group border-border text-muted hover:text-fg flex h-8 shrink-0 cursor-default items-center gap-1 border-r pr-1 pl-3 text-sm select-none",
                active && "bg-bg text-fg shadow-[inset_0_2px_0_var(--nx-accent)]",
              )}
            >
              <TabLabel tab={tab} sessions={sessions} active={active} />
              {/* Mouse only: the keyboard closes with Delete, the menu or Ctrl+Shift+W. */}
              <span
                aria-hidden
                data-testid="terminal-tab-close"
                title={t("terminal:tabs.closeTab")}
                onClick={(event) => {
                  event.stopPropagation();
                  void terminalManager.closeTab(tab.id);
                }}
                className={cn(
                  "hover:bg-surface-hover rounded-sm p-0.5 opacity-0 group-hover:opacity-100 focus-visible:opacity-100",
                  active && "opacity-100",
                )}
              >
                <X aria-hidden className="size-3" />
              </span>
            </div>
          </ContextMenu>
        );
      })}
    </div>
  );
}
