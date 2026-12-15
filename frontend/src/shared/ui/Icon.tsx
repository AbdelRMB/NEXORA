import type { LucideIcon } from "lucide-react";

import { cn } from "@/shared/ui/cn";

export type IconSize = "xs" | "sm" | "md" | "lg";
export type { LucideIcon };

const PIXELS: Record<IconSize, number> = { xs: 12, sm: 14, md: 16, lg: 20 };

export interface IconProps {
  icon: LucideIcon;
  size?: IconSize;
  /** Accessible name. Without it the icon is decorative and hidden from screen readers. */
  label?: string;
  className?: string;
}

/** The only way to render an icon: normalised sizes and stroke. */
export function Icon({ icon: Glyph, size = "md", label, className }: IconProps) {
  const px = PIXELS[size];
  return (
    <Glyph
      width={px}
      height={px}
      strokeWidth={size === "lg" ? 1.75 : 2}
      className={cn("shrink-0", className)}
      focusable="false"
      {...(label ? { role: "img", "aria-label": label } : { "aria-hidden": true })}
    />
  );
}
