import { describe, expect, it } from "vitest";

import { AppError } from "@/shared/lib/errors";
import { shouldRetry } from "@/shared/lib/query-client";

describe("shouldRetry", () => {
  it("retries retryable errors up to three times", () => {
    const error = new AppError("DB_BUSY", {}, true);
    expect(shouldRetry(0, error)).toBe(true);
    expect(shouldRetry(2, error)).toBe(true);
    expect(shouldRetry(3, error)).toBe(false);
  });

  it("never retries other errors", () => {
    expect(shouldRetry(0, new AppError("NOT_FOUND"))).toBe(false);
    expect(shouldRetry(0, new Error("boom"))).toBe(false);
  });
});
