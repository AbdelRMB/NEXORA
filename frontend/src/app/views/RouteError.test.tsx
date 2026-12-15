import {
  createMemoryHistory,
  createRootRoute,
  createRouter,
  RouterProvider,
} from "@tanstack/react-router";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, describe, expect, it, vi } from "vitest";

import { RouteError } from "@/app/views/RouteError";
import { AppService } from "@/mocks/bindings";
import { initI18n } from "@/shared/i18n";

describe("RouteError", () => {
  beforeAll(async () => {
    await initI18n("en");
  });

  it("contains a crashing view, logs it and retries", async () => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    const log = vi.spyOn(AppService, "LogFrontend");
    let fail = true;
    const rootRoute = createRootRoute({
      component: function Crashing() {
        if (fail) throw new Error("render failed");
        return <p>recovered</p>;
      },
    });
    const router = createRouter({
      routeTree: rootRoute,
      history: createMemoryHistory({ initialEntries: ["/"] }),
      defaultErrorComponent: RouteError,
    });
    render(<RouterProvider router={router} />);

    expect(await screen.findByRole("alert")).toHaveTextContent("An unexpected error occurred");
    expect(log).toHaveBeenCalledWith("error", expect.stringContaining("render failed"));

    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(await screen.findByText("recovered")).toBeInTheDocument();
  });
});
