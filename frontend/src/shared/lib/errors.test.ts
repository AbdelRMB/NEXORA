import { describe, expect, it } from "vitest";

import { AppError, toAppError, UNKNOWN_ERROR } from "@/shared/lib/errors";

describe("toAppError", () => {
  it("reads a structured Go error from the Wails cause", () => {
    const thrown = Object.assign(new Error("db locked"), {
      cause: { code: "DB_BUSY", params: { table: "projects" }, retryable: true },
    });

    const error = toAppError(thrown);

    expect(error).toBeInstanceOf(AppError);
    expect(error.code).toBe("DB_BUSY");
    expect(error.params).toEqual({ table: "projects" });
    expect(error.retryable).toBe(true);
    expect(error.cause).toBe(thrown);
  });

  it("falls back to UNKNOWN for anything else", () => {
    for (const thrown of [new Error("boom"), "text", null, { cause: "plain" }]) {
      const error = toAppError(thrown);
      expect(error.code).toBe(UNKNOWN_ERROR);
      expect(error.retryable).toBe(false);
    }
  });

  it("returns an AppError unchanged", () => {
    const error = new AppError("X");
    expect(toAppError(error)).toBe(error);
  });
});
