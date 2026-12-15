import { Slot } from "radix-ui";
import type { ButtonHTMLAttributes, Ref } from "react";

import { cn } from "@/shared/ui/cn";
import { Spinner } from "@/shared/ui/feedback";
import { Icon, type LucideIcon } from "@/shared/ui/Icon";
import { Tooltip } from "@/shared/ui/Tooltip";

export type ButtonVariant = "primary" | "secondary" | "ghost" | "danger";
export type ButtonSize = "xs" | "sm" | "md";

const BASE =
  "inline-flex shrink-0 select-none items-center justify-center whitespace-nowrap rounded-md font-medium transition-colors duration-fast disabled:pointer-events-none disabled:opacity-50";

const VARIANTS: Record<ButtonVariant, string> = {
  primary: "bg-accent text-accent-fg hover:bg-accent-hover",
  secondary: "border border-border bg-surface text-fg hover:bg-surface-hover",
  ghost: "text-muted hover:bg-surface-hover hover:text-fg data-[state=open]:bg-surface-hover",
  danger: "bg-danger-solid text-white hover:brightness-110",
};

const SIZES: Record<ButtonSize, string> = {
  xs: "h-6 gap-1 px-2 text-xs",
  sm: "h-7 gap-1.5 px-2.5 text-sm",
  md: "h-8 gap-2 px-3 text-sm",
};

const ICON_SIZES: Record<ButtonSize, string> = { xs: "size-6", sm: "size-7", md: "size-8" };

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
  size?: ButtonSize;
  loading?: boolean;
  icon?: LucideIcon;
  /** Renders the child element (a link…) with the button styles. */
  asChild?: boolean;
  ref?: Ref<HTMLButtonElement>;
}

export function Button({
  variant = "secondary",
  size = "sm",
  loading = false,
  icon,
  asChild = false,
  className,
  disabled,
  children,
  type = "button",
  ...props
}: ButtonProps) {
  const classes = cn(BASE, VARIANTS[variant], SIZES[size], className);
  if (asChild) {
    return (
      <Slot.Root className={classes} {...props}>
        {children}
      </Slot.Root>
    );
  }
  return (
    <button
      type={type}
      className={classes}
      disabled={disabled === true || loading}
      aria-busy={loading || undefined}
      {...props}
    >
      {loading ? <Spinner size="sm" /> : icon && <Icon icon={icon} size="sm" />}
      {children}
    </button>
  );
}

export interface IconButtonProps extends Omit<ButtonProps, "children" | "icon" | "asChild"> {
  icon: LucideIcon;
  /** Accessible name, also shown in the tooltip. */
  label: string;
  shortcut?: string | undefined;
  /** Shows the tooltip (default true). */
  tooltip?: boolean;
  tooltipSide?: "top" | "right" | "bottom" | "left";
}

export function IconButton({
  icon,
  label,
  shortcut,
  tooltip = true,
  tooltipSide,
  variant = "ghost",
  size = "sm",
  className,
  loading = false,
  disabled,
  type = "button",
  ...props
}: IconButtonProps) {
  const button = (
    <button
      type={type}
      aria-label={label}
      className={cn(BASE, VARIANTS[variant], ICON_SIZES[size], className)}
      disabled={disabled === true || loading}
      aria-busy={loading || undefined}
      {...props}
    >
      {loading ? <Spinner /> : <Icon icon={icon} size={size === "md" ? "md" : "sm"} />}
    </button>
  );
  if (!tooltip) {
    return button;
  }
  return (
    <Tooltip content={label} shortcut={shortcut} {...(tooltipSide ? { side: tooltipSide } : {})}>
      {button}
    </Tooltip>
  );
}
