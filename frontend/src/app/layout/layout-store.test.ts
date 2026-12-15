import { describe, expect, it } from "vitest";

import { normalizeOrder, useSidebar } from "@/app/layout/layout-store";
import { NAV_IDS } from "@/app/layout/nav";

describe("sidebar configuration", () => {
  it("persists the order and the hidden entries", () => {
    const order = [...NAV_IDS].reverse();
    useSidebar.getState().setOrder(order);
    useSidebar.getState().setHidden("snippets", true);

    const saved = JSON.parse(localStorage.getItem("nexora.sidebar") ?? "{}") as {
      state: { order: string[]; hidden: string[] };
    };
    expect(saved.state.order).toEqual(order);
    expect(saved.state.hidden).toEqual(["snippets"]);
    useSidebar.getState().reset();
  });

  it("restores the configuration after a restart", async () => {
    localStorage.setItem(
      "nexora.sidebar",
      JSON.stringify({
        state: { order: ["settings", "notes"], hidden: ["tasks", "settings"] },
        version: 1,
      }),
    );
    await useSidebar.persist.rehydrate();
    const { order, hidden } = useSidebar.getState();
    expect(order.slice(0, 2)).toEqual(["settings", "notes"]);
    expect(order).toHaveLength(NAV_IDS.length);
    // Settings can never be hidden.
    expect(hidden).toEqual(["tasks"]);
    useSidebar.getState().reset();
  });

  it("never hides Settings", () => {
    useSidebar.getState().setHidden("settings", true);
    expect(useSidebar.getState().hidden).not.toContain("settings");
  });

  it("drops unknown ids and appends new entries", () => {
    expect(normalizeOrder(["removed", "notes"])).toEqual([
      "notes",
      ...NAV_IDS.filter((id) => id !== "notes"),
    ]);
  });
});
