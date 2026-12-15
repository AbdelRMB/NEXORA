import { Tooltip as TooltipPrimitive } from "radix-ui";
import type { ReactNode } from "react";

import { KbdSequence } from "@/shared/ui/Kbd";

export function TooltipProvider({ children }: { children: ReactNode }) {
  return (
    <TooltipPrimitive.Provider delayDuration={500} skipDelayDuration={300}>
      {children}
    </TooltipPrimitive.Provider>
  );
}

export interface TooltipProps {
  content: ReactNode;
  /** Shortcut shown next to the text, e.g. "Mod+B". */
  shortcut?: string | undefined;
  side?: "top" | "right" | "bottom" | "left";
  children: ReactNode;
}

export function Tooltip({ content, shortcut, side = "bottom", children }: TooltipProps) {
  return (
    <TooltipPrimitive.Root>
      <TooltipPrimitive.Trigger asChild>{children}</TooltipPrimitive.Trigger>
      <TooltipPrimitive.Portal>
        <TooltipPrimitive.Content
          side={side}
          sideOffset={6}
          collisionPadding={8}
          className="nx-fade-in border-border bg-bg-elevated text-fg z-(--nx-z-tooltip) flex max-w-xs items-center gap-2 rounded-md border px-2 py-1 text-xs shadow-md"
        >
          {content}
          {shortcut && <KbdSequence keys={shortcut} />}
        </TooltipPrimitive.Content>
      </TooltipPrimitive.Portal>
    </TooltipPrimitive.Root>
  );
}
