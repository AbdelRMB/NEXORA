import { act, screen, within } from "@testing-library/react";
import { Keyboard, Sun } from "lucide-react";
import { beforeAll, describe, expect, it, vi } from "vitest";

import { commands } from "@/shared/commands";
import { initI18n } from "@/shared/i18n";
import { renderWithProviders } from "@/test/render";

import { CommandPalette } from "./CommandPalette";
import { usePalette } from "./store";

describe("CommandPalette", () => {
  beforeAll(async () => {
    await initI18n("fr");
  });

  it("puts the best match first and runs it with Enter", async () => {
    const light = vi.fn();
    const help = vi.fn();
    const off = commands.registerAll([
      {
        id: "shortcuts.help",
        titleKey: "commands:shortcuts.help",
        groupKey: "commands:groups.general",
        icon: Keyboard,
        run: help,
      },
      {
        id: "theme.light",
        titleKey: "commands:theme.light",
        groupKey: "commands:groups.appearance",
        icon: Sun,
        run: light,
      },
    ]);
    const { user } = renderWithProviders(<CommandPalette />);
    act(() => {
      usePalette.getState().setOpen(true);
    });
    await user.type(await screen.findByRole("combobox"), "clair");
    const options = within(screen.getByRole("listbox")).getAllByRole("option");
    expect(options[0]).toHaveTextContent("Utiliser le thème clair");
    await user.keyboard("{Enter}");
    await vi.waitFor(() => {
      expect(light).toHaveBeenCalledOnce();
    });
    expect(help).not.toHaveBeenCalled();
    off();
  });
});
