import { X } from "lucide-react";
import { Avatar as AvatarPrimitive } from "radix-ui";
import type { ReactNode } from "react";

import { cn } from "@/shared/ui/cn";
import { Icon } from "@/shared/ui/Icon";

export type Tone = "neutral" | "accent" | "success" | "warning" | "danger" | "info";

const BADGE_TONES: Record<Tone, string> = {
  neutral: "bg-surface text-muted",
  accent: "bg-accent-subtle text-accent-text",
  success: "bg-success/15 text-success",
  warning: "bg-warning/15 text-warning",
  danger: "bg-danger/15 text-danger",
  info: "bg-info/15 text-info",
};

export function Badge({
  tone = "neutral",
  children,
  className,
}: {
  tone?: Tone;
  children: ReactNode;
  className?: string;
}) {
  return (
    <span
      className={cn(
        "inline-flex h-[18px] min-w-[18px] items-center justify-center rounded-full px-1.5 text-2xs font-medium tabular-nums",
        BADGE_TONES[tone],
        className,
      )}
    >
      {children}
    </span>
  );
}

/** A label with a user-chosen colour (#rrggbb). */
export function Tag({
  color,
  children,
  onRemove,
  removeLabel,
}: {
  color?: string;
  children: ReactNode;
  onRemove?: () => void;
  removeLabel?: string;
}) {
  return (
    <span
      className="border-border text-fg inline-flex h-5 items-center gap-1 rounded-sm border px-1.5 text-xs"
      style={
        color
          ? {
              borderColor: `color-mix(in srgb, ${color} 45%, transparent)`,
              background: `color-mix(in srgb, ${color} 14%, transparent)`,
            }
          : undefined
      }
    >
      {color && (
        <span aria-hidden className="size-1.5 rounded-full" style={{ background: color }} />
      )}
      {children}
      {onRemove && (
        <button
          type="button"
          aria-label={removeLabel}
          onClick={onRemove}
          className="text-faint hover:text-fg -mr-0.5 rounded-sm px-0.5 leading-none"
        >
          <Icon icon={X} size="xs" />
        </button>
      )}
    </span>
  );
}

const DOT_TONES: Record<Tone, string> = {
  neutral: "bg-faint",
  accent: "bg-accent",
  success: "bg-success",
  warning: "bg-warning",
  danger: "bg-danger",
  info: "bg-info",
};

/** A small coloured dot. `label` is read by screen readers. */
export function StatusDot({ tone, label }: { tone: Tone; label?: string }) {
  return (
    <span
      className={cn("inline-block size-2 shrink-0 rounded-full", DOT_TONES[tone])}
      {...(label ? { role: "img", "aria-label": label } : { "aria-hidden": true })}
    />
  );
}

function initials(name: string): string {
  return name
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((part) => part[0]?.toUpperCase() ?? "")
    .join("");
}

export function Avatar({
  name,
  src,
  size = 24,
}: {
  name: string;
  src?: string | undefined;
  size?: number;
}) {
  return (
    <AvatarPrimitive.Root
      className="bg-surface text-muted inline-flex shrink-0 items-center justify-center overflow-hidden rounded-full text-2xs font-semibold"
      style={{ width: size, height: size }}
    >
      {src && <AvatarPrimitive.Image src={src} alt={name} className="size-full object-cover" />}
      <AvatarPrimitive.Fallback aria-label={name}>{initials(name)}</AvatarPrimitive.Fallback>
    </AvatarPrimitive.Root>
  );
}
