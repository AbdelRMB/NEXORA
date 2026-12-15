import { useTranslation } from "react-i18next";

/** Formats bytes with the largest unit that keeps the value >= 1 (base 1024). */
export function formatBytes(bytes: number, locale: string): string {
  const units = ["byte", "kilobyte", "megabyte", "gigabyte", "terabyte"] as const;
  let value = bytes;
  let unit = 0;
  while (Math.abs(value) >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  return new Intl.NumberFormat(locale, {
    style: "unit",
    unit: units[unit],
    unitDisplay: "short",
    maximumFractionDigits: unit === 0 ? 0 : 1,
  }).format(value);
}

/** Formats a duration in milliseconds with its largest meaningful unit. */
export function formatDuration(ms: number, locale: string): string {
  const steps = [
    ["day", 86_400_000],
    ["hour", 3_600_000],
    ["minute", 60_000],
    ["second", 1000],
  ] as const;
  for (const [unit, size] of steps) {
    if (Math.abs(ms) >= size) {
      return new Intl.NumberFormat(locale, {
        style: "unit",
        unit,
        unitDisplay: "long",
        maximumFractionDigits: 1,
      }).format(ms / size);
    }
  }
  return new Intl.NumberFormat(locale, {
    style: "unit",
    unit: "millisecond",
    unitDisplay: "short",
  }).format(Math.round(ms));
}

export function formatNumber(value: number, locale: string, options?: Intl.NumberFormatOptions) {
  return new Intl.NumberFormat(locale, options).format(value);
}

export function formatDateTime(
  date: Date | number,
  locale: string,
  options: Intl.DateTimeFormatOptions = { dateStyle: "medium", timeStyle: "short" },
) {
  return new Intl.DateTimeFormat(locale, options).format(date);
}

/** "3 minutes ago", "in 2 days"… relative to `now`. */
export function formatRelativeTime(date: Date | number, locale: string, now = Date.now()) {
  const diff = (typeof date === "number" ? date : date.getTime()) - now;
  const steps = [
    ["year", 31_536_000_000],
    ["month", 2_592_000_000],
    ["week", 604_800_000],
    ["day", 86_400_000],
    ["hour", 3_600_000],
    ["minute", 60_000],
  ] as const;
  const format = new Intl.RelativeTimeFormat(locale, { numeric: "auto" });
  for (const [unit, size] of steps) {
    if (Math.abs(diff) >= size) {
      return format.format(Math.round(diff / size), unit);
    }
  }
  return format.format(Math.round(diff / 1000), "second");
}

/** Formatting helpers bound to the active language. */
export function useFormat() {
  const { i18n } = useTranslation();
  const locale = i18n.language;
  return {
    bytes: (bytes: number) => formatBytes(bytes, locale),
    duration: (ms: number) => formatDuration(ms, locale),
    number: (value: number, options?: Intl.NumberFormatOptions) =>
      formatNumber(value, locale, options),
    dateTime: (date: Date | number, options?: Intl.DateTimeFormatOptions) =>
      formatDateTime(date, locale, options),
    relative: (date: Date | number) => formatRelativeTime(date, locale),
  };
}
