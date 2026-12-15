import { describe, expect, it } from "vitest";

import {
  formatBytes,
  formatDuration,
  formatNumber,
  formatRelativeTime,
} from "@/shared/i18n/format";

// Intl output may use narrow no-break spaces: normalise them for comparison.
const n = (value: string) => value.replace(/[\u00a0\u202f]/g, " ");

describe("formatting", () => {
  it("formats sizes in both languages", () => {
    expect(n(formatBytes(512, "en"))).toBe("512 byte");
    expect(n(formatBytes(1536, "en"))).toBe("1.5 kB");
    expect(n(formatBytes(1536, "fr"))).toBe("1,5 ko");
  });

  it("formats durations with the largest unit", () => {
    expect(n(formatDuration(90_000, "en"))).toBe("1.5 minutes");
    expect(n(formatDuration(7_200_000, "fr"))).toBe("2 heures");
    expect(n(formatDuration(250, "en"))).toBe("250 ms");
  });

  it("formats numbers with the language separators", () => {
    expect(n(formatNumber(1234567.5, "en"))).toBe("1,234,567.5");
    expect(n(formatNumber(1234567.5, "fr"))).toBe("1 234 567,5");
  });

  it("formats relative times", () => {
    const now = Date.UTC(2026, 0, 10);
    expect(formatRelativeTime(now - 3 * 60_000, "en", now)).toBe("3 minutes ago");
    expect(formatRelativeTime(now - 86_400_000, "fr", now)).toBe("hier");
  });
});
