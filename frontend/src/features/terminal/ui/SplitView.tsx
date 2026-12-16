import { Group, Panel, Separator } from "react-resizable-panels";

import type { Pane } from "../layout";
import { TerminalPane } from "./TerminalPane";

const SEPARATOR =
  "bg-border data-[separator=hover]:bg-accent data-[separator=active]:bg-accent shrink-0 transition-colors";

/** The splits of a tab, drawn recursively. */
export function SplitView({
  pane,
  activePane,
  zoomed,
}: {
  pane: Pane;
  activePane: string;
  zoomed: string | null;
}) {
  const split = pane.kind === "split";
  return <Node pane={pane} activePane={activePane} zoomed={zoomed} split={split} />;
}

function findPane(pane: Pane, id: string): Pane | null {
  if (pane.id === id) return pane;
  if (pane.kind === "leaf") return null;
  return findPane(pane.children[0], id) ?? findPane(pane.children[1], id);
}

function Node({
  pane,
  activePane,
  zoomed,
  split,
}: {
  pane: Pane;
  activePane: string;
  zoomed: string | null;
  split: boolean;
}) {
  if (zoomed) {
    const z = findPane(pane, zoomed);
    if (z?.kind === "leaf")
      return <TerminalPane sessionId={z.sessionId} paneId={z.id} active split={false} />;
  }
  if (pane.kind === "leaf") {
    return (
      <TerminalPane
        sessionId={pane.sessionId}
        paneId={pane.id}
        active={pane.id === activePane}
        split={split}
      />
    );
  }
  const [a, b] = pane.children;
  return (
    <Group
      orientation={pane.direction === "row" ? "horizontal" : "vertical"}
      className="h-full w-full"
    >
      <Panel id={a.id} defaultSize={`${String(Math.round(pane.ratio * 100))}%`} minSize={60}>
        <Node pane={a} activePane={activePane} zoomed={null} split={split} />
      </Panel>
      <Separator className={pane.direction === "row" ? `${SEPARATOR} w-px` : `${SEPARATOR} h-px`} />
      <Panel id={b.id} minSize={60}>
        <Node pane={b} activePane={activePane} zoomed={null} split={split} />
      </Panel>
    </Group>
  );
}
