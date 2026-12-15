import { Check, ChevronRight } from "lucide-react";
import { ContextMenu as ContextPrimitive, DropdownMenu as DropdownPrimitive } from "radix-ui";
import type { ReactNode } from "react";

import { cn } from "@/shared/ui/cn";
import { Icon, type LucideIcon } from "@/shared/ui/Icon";
import { KbdSequence } from "@/shared/ui/Kbd";
import { POPOVER_CLASSES } from "@/shared/ui/Select";

export type MenuEntry =
  | {
      kind: "item";
      id: string;
      label: string;
      icon?: LucideIcon;
      shortcut?: string | undefined;
      danger?: boolean;
      disabled?: boolean;
      onSelect: () => void;
    }
  | {
      kind: "checkbox";
      id: string;
      label: string;
      checked: boolean;
      disabled?: boolean;
      onCheckedChange: (checked: boolean) => void;
    }
  | { kind: "separator"; id: string }
  | { kind: "label"; id: string; label: string }
  | { kind: "sub"; id: string; label: string; icon?: LucideIcon; items: readonly MenuEntry[] };

const ITEM =
  "flex h-7 cursor-default select-none items-center gap-2 rounded-sm px-2 outline-none data-[disabled]:opacity-50 data-[highlighted]:bg-surface-hover data-[state=open]:bg-surface-hover";

type Parts = typeof DropdownPrimitive | typeof ContextPrimitive;

function Entries({ parts: P, items }: { parts: Parts; items: readonly MenuEntry[] }) {
  return items.map((entry) => {
    switch (entry.kind) {
      case "separator":
        return <P.Separator key={entry.id} className="bg-border -mx-1 my-1 h-px" />;
      case "label":
        return (
          <P.Label key={entry.id} className="text-faint px-2 py-1 text-xs font-medium">
            {entry.label}
          </P.Label>
        );
      case "checkbox":
        return (
          <P.CheckboxItem
            key={entry.id}
            checked={entry.checked}
            disabled={entry.disabled === true}
            onCheckedChange={entry.onCheckedChange}
            onSelect={(event) => {
              event.preventDefault();
            }}
            className={ITEM}
          >
            <span className="flex size-3.5 items-center justify-center">
              <P.ItemIndicator>
                <Icon icon={Check} size="sm" />
              </P.ItemIndicator>
            </span>
            {entry.label}
          </P.CheckboxItem>
        );
      case "sub":
        return (
          <P.Sub key={entry.id}>
            <P.SubTrigger className={ITEM}>
              {entry.icon && <Icon icon={entry.icon} size="sm" className="text-muted" />}
              {entry.label}
              <Icon icon={ChevronRight} size="sm" className="text-faint ml-auto" />
            </P.SubTrigger>
            <P.Portal>
              <P.SubContent sideOffset={4} className={cn(POPOVER_CLASSES, "min-w-44")}>
                <Entries parts={P} items={entry.items} />
              </P.SubContent>
            </P.Portal>
          </P.Sub>
        );
      case "item":
        return (
          <P.Item
            key={entry.id}
            disabled={entry.disabled === true}
            onSelect={entry.onSelect}
            className={cn(ITEM, entry.danger && "text-danger")}
          >
            {entry.icon && (
              <Icon icon={entry.icon} size="sm" className={entry.danger ? "" : "text-muted"} />
            )}
            <span className="flex-1 truncate">{entry.label}</span>
            {entry.shortcut && <KbdSequence keys={entry.shortcut} className="ml-4" />}
          </P.Item>
        );
    }
  });
}

export interface DropdownMenuProps {
  trigger: ReactNode;
  items: readonly MenuEntry[];
  align?: "start" | "center" | "end";
}

/** Menu opened by a button. `trigger` must be a single focusable element. */
export function DropdownMenu({ trigger, items, align = "start" }: DropdownMenuProps) {
  return (
    <DropdownPrimitive.Root>
      <DropdownPrimitive.Trigger asChild>{trigger}</DropdownPrimitive.Trigger>
      <DropdownPrimitive.Portal>
        <DropdownPrimitive.Content
          align={align}
          sideOffset={4}
          className={cn(POPOVER_CLASSES, "min-w-48")}
        >
          <Entries parts={DropdownPrimitive} items={items} />
        </DropdownPrimitive.Content>
      </DropdownPrimitive.Portal>
    </DropdownPrimitive.Root>
  );
}

/** Right-click menu (also opened by the Menu key or Shift+F10). */
export function ContextMenu({
  items,
  children,
}: {
  items: readonly MenuEntry[];
  children: ReactNode;
}) {
  return (
    <ContextPrimitive.Root>
      <ContextPrimitive.Trigger asChild>{children}</ContextPrimitive.Trigger>
      <ContextPrimitive.Portal>
        <ContextPrimitive.Content className={cn(POPOVER_CLASSES, "min-w-48")}>
          <Entries parts={ContextPrimitive} items={items} />
        </ContextPrimitive.Content>
      </ContextPrimitive.Portal>
    </ContextPrimitive.Root>
  );
}
