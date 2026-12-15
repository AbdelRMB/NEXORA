import { render, screen } from "@testing-library/react";
import { beforeAll, describe, expect, it, vi } from "vitest";

import { App } from "@/app/App";
import { initI18n } from "@/shared/i18n";
import { ipc } from "@/shared/lib/ipc";

vi.mock("@/shared/lib/ipc", () => ({
  ipc: { app: { info: vi.fn() } },
}));

describe("App", () => {
  beforeAll(async () => {
    await initI18n("en");
  });

  it("shows the application version", async () => {
    vi.mocked(ipc.app.info).mockResolvedValue({
      version: "1.2.3",
      commit: "abc",
      os: "windows",
      arch: "amd64",
      goVersion: "go1.27",
    });

    render(<App />);

    expect(await screen.findByText(/Version 1\.2\.3/)).toBeInTheDocument();
  });

  it("shows an error when the backend call fails", async () => {
    vi.mocked(ipc.app.info).mockRejectedValue(new Error("boom"));

    render(<App />);

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Unable to load application information.",
    );
  });
});
