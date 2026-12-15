import { screen } from "@testing-library/react";
import { beforeAll, describe, expect, it, vi } from "vitest";

import { App } from "@/app/App";
import { mockAppInfo } from "@/mocks/bindings";
import { initI18n } from "@/shared/i18n";
import { AppError } from "@/shared/lib/errors";
import { ipc } from "@/shared/lib/ipc";
import { renderWithProviders } from "@/test/render";

describe("App", () => {
  beforeAll(async () => {
    await initI18n("en");
  });

  it("shows the application version from the backend", async () => {
    renderWithProviders(<App />);

    expect(
      await screen.findByText(`Version ${mockAppInfo.version}`, { exact: false }),
    ).toBeInTheDocument();
  });

  it("shows an error when the backend call fails", async () => {
    vi.spyOn(ipc.app, "info").mockRejectedValue(new AppError("UNKNOWN"));

    renderWithProviders(<App />);

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Unable to load application information.",
    );
  });
});
