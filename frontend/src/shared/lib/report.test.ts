import { afterEach, describe, expect, it, vi } from "vitest";

import { AppService } from "@/mocks/bindings";
import { describeError, installGlobalErrorReporting } from "@/shared/lib/report";

let uninstall: () => void = () => undefined;
afterEach(() => {
  uninstall();
});

describe("error reporting", () => {
  it("describes errors with the top of their stack", () => {
    const error = new Error("boom");
    expect(describeError(error)).toMatch(/^Error: boom\n/);
    expect(describeError(error).split("\n").length).toBeLessThanOrEqual(9);
    expect(describeError("plain")).toBe("plain");
  });

  it("sends uncaught errors and rejections to the backend log", async () => {
    const log = vi.spyOn(AppService, "LogFrontend");
    uninstall = installGlobalErrorReporting();
    window.dispatchEvent(new ErrorEvent("error", { error: new TypeError("bad"), message: "bad" }));
    const rejection = new Event("unhandledrejection") as PromiseRejectionEvent;
    Object.defineProperty(rejection, "reason", { value: new Error("lost") });
    window.dispatchEvent(rejection);
    await vi.waitFor(() => {
      expect(log).toHaveBeenCalledTimes(2);
    });
    expect(log.mock.calls[0]?.[0]).toBe("error");
    expect(log.mock.calls[0]?.[1]).toContain("TypeError: bad");
    expect(log.mock.calls[1]?.[1]).toContain("unhandled rejection: Error: lost");
  });
});
