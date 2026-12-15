import { LoaderCircle } from "lucide-react";
import { Progress } from "radix-ui";

import { cn } from "@/shared/ui/cn";
import { Icon, type IconSize } from "@/shared/ui/Icon";

/** Busy indicator. With a label it is announced; without, it is decorative. */
export function Spinner({ size = "sm", label }: { size?: IconSize; label?: string }) {
  return (
    <span role={label ? "status" : undefined} className="inline-flex">
      <Icon
        icon={LoaderCircle}
        size={size}
        className="animate-spin motion-reduce:animate-none"
        {...(label ? { label } : {})}
      />
    </span>
  );
}

export function Skeleton({ className }: { className?: string }) {
  return (
    <div
      aria-hidden
      className={cn("bg-surface animate-pulse rounded-md motion-reduce:animate-none", className)}
    />
  );
}

export interface ProgressBarProps {
  /** 0 to `max`; null for an indeterminate progress. */
  value: number | null;
  max?: number;
  label: string;
  className?: string;
}

export function ProgressBar({ value, max = 100, label, className }: ProgressBarProps) {
  const percent = value === null ? null : Math.min(100, Math.max(0, (value / max) * 100));
  return (
    <Progress.Root
      value={value}
      max={max}
      aria-label={label}
      className={cn("bg-surface relative h-1.5 w-full overflow-hidden rounded-full", className)}
    >
      <Progress.Indicator
        className={cn(
          "bg-accent h-full rounded-full transition-[width] duration-base",
          percent === null && "w-1/3 animate-pulse",
        )}
        style={percent === null ? undefined : { width: `${String(percent)}%` }}
      />
    </Progress.Root>
  );
}
