import { useEffect, useState } from "react";

import { useFormat } from "@/shared/i18n/format";
import { Tooltip } from "@/shared/ui/Tooltip";

const REFRESH_MS = 30_000;

/** "3 minutes ago", refreshed automatically; the tooltip shows the exact date. */
export function RelativeTime({ date, className }: { date: Date | number; className?: string }) {
  const format = useFormat();
  const [, setTick] = useState(0);
  useEffect(() => {
    const timer = setInterval(() => {
      setTick((n) => n + 1);
    }, REFRESH_MS);
    return () => {
      clearInterval(timer);
    };
  }, []);
  const value = typeof date === "number" ? new Date(date) : date;
  return (
    <Tooltip content={format.dateTime(value, { dateStyle: "full", timeStyle: "medium" })}>
      <time dateTime={value.toISOString()} className={className} tabIndex={0}>
        {format.relative(value)}
      </time>
    </Tooltip>
  );
}
