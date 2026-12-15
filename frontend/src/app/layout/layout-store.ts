import { create } from "zustand";
import { persist } from "zustand/middleware";

import { NAV_IDS, NAV_ITEMS } from "@/app/layout/nav";

interface SidebarState {
  /** Order of the sidebar entries (ids of NAV_ITEMS). */
  order: string[];
  hidden: string[];
  setOrder: (order: string[]) => void;
  setHidden: (id: string, hidden: boolean) => void;
  reset: () => void;
}

const isLocked = (id: string) => NAV_ITEMS.some((item) => item.id === id && item.locked);

/** Keeps known ids only and appends entries added by a newer version. */
export function normalizeOrder(order: readonly string[]): string[] {
  const known = order.filter((id) => NAV_IDS.includes(id));
  return [...new Set([...known, ...NAV_IDS])];
}

export const useSidebar = create<SidebarState>()(
  persist(
    (set) => ({
      order: [...NAV_IDS],
      hidden: [],
      setOrder: (order) => {
        set({ order: normalizeOrder(order) });
      },
      setHidden: (id, hidden) => {
        if (isLocked(id)) return;
        set((state) => ({
          hidden: hidden
            ? [...new Set([...state.hidden, id])]
            : state.hidden.filter((h) => h !== id),
        }));
      },
      reset: () => {
        set({ order: [...NAV_IDS], hidden: [] });
      },
    }),
    {
      name: "nexora.sidebar",
      version: 1,
      partialize: ({ order, hidden }) => ({ order, hidden }),
      merge: (persisted, current) => {
        const saved = (persisted ?? {}) as Partial<SidebarState>;
        return {
          ...current,
          order: normalizeOrder(saved.order ?? current.order),
          hidden: (saved.hidden ?? []).filter((id) => NAV_IDS.includes(id) && !isLocked(id)),
        };
      },
    },
  ),
);

/** Visible entries in the user's order. */
export function useVisibleNavItems() {
  const order = useSidebar((state) => state.order);
  const hidden = useSidebar((state) => state.hidden);
  return order
    .filter((id) => !hidden.includes(id))
    .map((id) => NAV_ITEMS.find((item) => item.id === id))
    .filter((item) => item !== undefined);
}

type ShellDialog = "shortcuts" | "customizeSidebar" | null;

/** Dialogs opened by commands (not persisted). */
export const useShellDialog = create<{ open: ShellDialog; setOpen: (open: ShellDialog) => void }>(
  (set) => ({
    open: null,
    setOpen: (open) => {
      set({ open });
    },
  }),
);
