import type { PanelImperativeHandle } from "react-resizable-panels";
import { create } from "zustand";

export type PanelId = "sidebar" | "bottom" | "right";

/** Size used when a panel is opened for the first time (pixels). */
const OPEN_SIZE: Record<PanelId, number> = { sidebar: 208, bottom: 260, right: 320 };

const handles = new Map<PanelId, PanelImperativeHandle>();

export function bindPanel(id: PanelId, handle: PanelImperativeHandle | null) {
  if (handle) handles.set(id, handle);
  else handles.delete(id);
}

/** Which panels are collapsed, kept up to date by the shell. */
export const usePanelState = create<Record<PanelId, boolean>>(() => ({
  sidebar: false,
  bottom: true,
  right: true,
}));

/** Opens a panel if it is collapsed. */
export function openPanel(id: PanelId) {
  if (handles.get(id)?.isCollapsed()) togglePanel(id);
}

export function togglePanel(id: PanelId) {
  const handle = handles.get(id);
  if (!handle) return;
  if (!handle.isCollapsed()) {
    handle.collapse();
    return;
  }
  handle.expand();
  // A panel that was never resized reopens at its minimum size (or stays
  // collapsed): give it a comfortable size instead.
  if (handle.isCollapsed() || handle.getSize().inPixels < OPEN_SIZE[id] / 2) {
    handle.resize(OPEN_SIZE[id]);
  }
}
