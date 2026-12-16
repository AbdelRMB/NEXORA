import { create } from "zustand";
import { persist } from "zustand/middleware";

import { type Criteria, EMPTY_CRITERIA, type GroupKey, type Sort } from "./catalog";
import { resetProjectTabs } from "./view/tab-store";

export type Layout = "list" | "grid";

/** A named combination of filters, sort and group. */
export interface SavedView {
  id: string;
  name: string;
  criteria: Criteria;
  sort: Sort;
  group: GroupKey;
}

interface ListState {
  layout: Layout;
  criteria: Criteria;
  sort: Sort;
  group: GroupKey;
  views: SavedView[];
  setLayout: (layout: Layout) => void;
  setCriteria: (patch: Partial<Criteria>) => void;
  clearFilters: () => void;
  setSort: (sort: Sort) => void;
  setGroup: (group: GroupKey) => void;
  saveView: (name: string) => SavedView;
  applyView: (id: string) => void;
  deleteView: (id: string) => void;
}

export const DEFAULT_SORT: Sort = { key: "name", descending: false };

/** The list of the Projects view: layout, filters and saved views survive restarts. */
export const useProjectList = create<ListState>()(
  persist(
    (set, get) => ({
      layout: "list",
      criteria: EMPTY_CRITERIA,
      sort: DEFAULT_SORT,
      group: "none",
      views: [],
      setLayout: (layout) => {
        set({ layout });
      },
      setCriteria: (patch) => {
        set((s) => ({ criteria: { ...s.criteria, ...patch } }));
      },
      clearFilters: () => {
        set((s) => ({
          criteria: { ...EMPTY_CRITERIA, text: s.criteria.text, view: s.criteria.view },
        }));
      },
      setSort: (sort) => {
        set({ sort });
      },
      setGroup: (group) => {
        set({ group });
      },
      saveView: (name) => {
        const { criteria, sort, group, views } = get();
        const view: SavedView = {
          id: `view-${String(Date.now())}`,
          name: name.trim(),
          criteria: { ...criteria, text: "" },
          sort,
          group,
        };
        set({ views: [...views.filter((v) => v.name !== view.name), view] });
        return view;
      },
      applyView: (id) => {
        const view = get().views.find((v) => v.id === id);
        if (view) {
          set({
            criteria: { ...EMPTY_CRITERIA, ...view.criteria },
            sort: view.sort,
            group: view.group,
          });
        }
      },
      deleteView: (id) => {
        set((s) => ({ views: s.views.filter((v) => v.id !== id) }));
      },
    }),
    {
      name: "nexora.projects.list",
      version: 1,
      // The search text is not kept between sessions.
      partialize: (s) => ({
        layout: s.layout,
        criteria: { ...s.criteria, text: "" },
        sort: s.sort,
        group: s.group,
        views: s.views,
      }),
    },
  ),
);

/** Back to the defaults, tabs of the projects included (tests). */
export function resetProjectList(): void {
  resetProjectTabs();
  useProjectList.setState({
    layout: "list",
    criteria: EMPTY_CRITERIA,
    sort: DEFAULT_SORT,
    group: "none",
    views: [],
  });
}
