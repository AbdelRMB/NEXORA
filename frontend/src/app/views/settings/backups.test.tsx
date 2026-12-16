import { createMemoryHistory } from "@tanstack/react-router";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeAll, describe, expect, it } from "vitest";

import { App } from "@/app/App";
import { createAppRouter } from "@/app/router";
import { BackupKind, mockBackups, mockEmit, mockSettings } from "@/mocks/bindings";
import { initI18n } from "@/shared/i18n";

async function renderGeneral() {
  const router = createAppRouter(createMemoryHistory({ initialEntries: ["/settings/general"] }));
  render(<App router={router} />);
  await screen.findByRole("heading", { name: "Backups" });
}

describe("settings › general › backups", () => {
  beforeAll(async () => {
    await initI18n("en");
  });

  it("makes a backup and restores one after confirmation", async () => {
    mockBackups.files.push({
      name: "nexora-daily-20260301-080000.db",
      kind: BackupKind.BackupDaily,
      createdAt: Date.UTC(2026, 2, 1, 8),
      size: 2048,
    });
    await renderGeneral();
    expect(await screen.findByText("Daily")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Back up now" }));
    expect(await screen.findByText("Manual")).toBeInTheDocument();

    const daily = screen.getAllByRole("button", { name: "Restore" }).at(-1);
    if (!daily) throw new Error("no backup listed");
    fireEvent.click(daily);
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent("The current database is kept in the backups folder.");
    fireEvent.click(within(dialog).getByRole("button", { name: "Restore and restart" }));
    await waitFor(() => {
      expect(mockBackups.restored).toEqual(["nexora-daily-20260301-080000.db"]);
    });
  });

  it("saves the backup settings", async () => {
    await renderGeneral();
    fireEvent.click(screen.getByRole("switch", { name: "Back up every day" }));
    await waitFor(() => {
      expect(mockSettings["backup.daily"]).toBe(false);
    });
    fireEvent.change(screen.getByRole("spinbutton", { name: "Daily backups kept" }), {
      target: { value: "14" },
    });
    await waitFor(() => {
      expect(mockSettings["backup.keep"]).toBe(14);
    });
  });

  it("warns when the database is damaged", async () => {
    await renderGeneral();
    mockEmit("app.databaseDamaged", { code: "DB_CORRUPTED" });
    expect(
      await screen.findByText("The database is damaged. Restore a backup in Settings › General."),
    ).toBeInTheDocument();
  });
});
