import {
  closestCenter,
  DndContext,
  type DragEndEvent,
  KeyboardSensor,
  PointerSensor,
  useSensor,
  useSensors,
} from "@dnd-kit/core";
import { restrictToHorizontalAxis } from "@dnd-kit/modifiers";
import {
  horizontalListSortingStrategy,
  SortableContext,
  sortableKeyboardCoordinates,
  useSortable,
} from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { X } from "lucide-react";
import { Tabs as TabsPrimitive } from "radix-ui";
import { type KeyboardEvent, type ReactNode, useRef } from "react";
import { useTranslation } from "react-i18next";

import { cn } from "@/shared/ui/cn";
import { Icon, type LucideIcon } from "@/shared/ui/Icon";

export interface TabItem<T extends string = string> {
  value: T;
  label: string;
  icon?: LucideIcon;
}

export interface TabsProps<T extends string> {
  value: T;
  onValueChange: (value: T) => void;
  items: readonly TabItem<T>[];
  label: string;
  variant?: "line" | "pill";
  children?: ReactNode;
  className?: string;
}

/** Content tabs (settings pages, project views). Arrow keys move between tabs. */
export function Tabs<T extends string>({
  value,
  onValueChange,
  items,
  label,
  variant = "line",
  children,
  className,
}: TabsProps<T>) {
  return (
    <TabsPrimitive.Root
      value={value}
      onValueChange={(next) => {
        onValueChange(next as T);
      }}
      className={cn("flex min-h-0 flex-col", className)}
    >
      <TabsPrimitive.List
        aria-label={label}
        className={cn(
          "flex shrink-0 items-center gap-1 overflow-x-auto [scrollbar-width:thin]",
          variant === "line" ? "border-border border-b px-2" : "p-1",
        )}
      >
        {items.map((item) => (
          <TabsPrimitive.Trigger
            key={item.value}
            value={item.value}
            className={cn(
              "text-muted hover:text-fg data-[state=active]:text-fg inline-flex shrink-0 items-center gap-1.5 text-sm font-medium transition-colors duration-fast",
              variant === "line"
                ? "-mb-px h-8 border-b-2 border-transparent px-2 data-[state=active]:border-accent"
                : "data-[state=active]:bg-surface h-6 rounded-md px-2",
            )}
          >
            {item.icon && <Icon icon={item.icon} size="sm" />}
            {item.label}
          </TabsPrimitive.Trigger>
        ))}
      </TabsPrimitive.List>
      {children}
    </TabsPrimitive.Root>
  );
}

export const TabsContent = TabsPrimitive.Content;

export interface TabBarItem {
  id: string;
  label: string;
  icon?: LucideIcon;
  closable?: boolean;
}

export interface TabBarProps {
  items: readonly TabBarItem[];
  activeId: string | undefined;
  onSelect: (id: string) => void;
  onClose?: (id: string) => void;
  /** Called with the new order after a drag. Omit to disable reordering. */
  onReorder?: (ids: string[]) => void;
  label: string;
}

function SortableTab({
  item,
  active,
  reorderable,
  onSelect,
  onClose,
  onKeyDown,
}: {
  item: TabBarItem;
  active: boolean;
  reorderable: boolean;
  onSelect: () => void;
  onClose: (() => void) | undefined;
  onKeyDown: (event: KeyboardEvent<HTMLDivElement>) => void;
}) {
  const { t } = useTranslation();
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
    id: item.id,
    disabled: !reorderable,
  });
  return (
    <div
      ref={setNodeRef}
      style={{ transform: CSS.Translate.toString(transform), transition }}
      {...attributes}
      {...listeners}
      role="tab"
      id={`tab-${item.id}`}
      aria-selected={active}
      tabIndex={active ? 0 : -1}
      onClick={onSelect}
      onKeyDown={onKeyDown}
      onAuxClick={(event) => {
        if (event.button === 1 && onClose) onClose();
      }}
      className={cn(
        "group border-border text-muted hover:text-fg flex h-8 shrink-0 cursor-default items-center gap-1.5 border-r pr-1 pl-3 text-sm select-none",
        active && "bg-bg text-fg shadow-[inset_0_2px_0_var(--nx-accent)]",
        isDragging && "z-10 opacity-80",
      )}
    >
      {item.icon && <Icon icon={item.icon} size="sm" />}
      <span className="max-w-48 truncate">{item.label}</span>
      {item.closable !== false && onClose ? (
        <button
          type="button"
          tabIndex={-1}
          aria-label={t("ui:tabs.close", { label: item.label })}
          onPointerDown={(event) => {
            event.stopPropagation();
          }}
          onClick={(event) => {
            event.stopPropagation();
            onClose();
          }}
          className={cn(
            "hover:bg-surface-hover rounded-sm p-0.5 opacity-0 group-hover:opacity-100 focus-visible:opacity-100",
            active && "opacity-100",
          )}
        >
          <Icon icon={X} size="xs" />
        </button>
      ) : (
        <span className="w-1" />
      )}
    </div>
  );
}

/**
 * Editor-like tab strip: closable (button, middle click, Delete) and
 * reorderable (drag, or Space then arrow keys).
 */
export function TabBar({ items, activeId, onSelect, onClose, onReorder, label }: TabBarProps) {
  const listRef = useRef<HTMLDivElement>(null);
  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 4 } }),
    useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
  );

  const focusTab = (id: string | undefined) => {
    if (!id) return;
    onSelect(id);
    listRef.current?.querySelector<HTMLElement>(`#tab-${globalThis.CSS.escape(id)}`)?.focus();
  };

  const handleKeyDown = (id: string) => (event: KeyboardEvent<HTMLDivElement>) => {
    const index = items.findIndex((item) => item.id === id);
    const keys: Record<string, number> = {
      ArrowRight: index + 1,
      ArrowLeft: index - 1,
      Home: 0,
      End: items.length - 1,
    };
    const target = keys[event.key];
    if (target !== undefined) {
      event.preventDefault();
      focusTab(items[(target + items.length) % items.length]?.id);
    } else if (event.key === "Delete" && onClose && items[index]?.closable !== false) {
      event.preventDefault();
      onClose(id);
    }
  };

  const handleDragEnd = ({ active, over }: DragEndEvent) => {
    if (!onReorder || !over || active.id === over.id) return;
    const ids = items.map((item) => item.id);
    const from = ids.indexOf(String(active.id));
    const to = ids.indexOf(String(over.id));
    ids.splice(to, 0, ...ids.splice(from, 1));
    onReorder(ids);
  };

  return (
    <DndContext
      sensors={sensors}
      collisionDetection={closestCenter}
      modifiers={[restrictToHorizontalAxis]}
      onDragEnd={handleDragEnd}
    >
      <SortableContext
        items={items.map((item) => item.id)}
        strategy={horizontalListSortingStrategy}
      >
        <div
          ref={listRef}
          role="tablist"
          aria-label={label}
          className="border-border bg-bg-subtle flex shrink-0 overflow-x-auto border-b [scrollbar-width:thin]"
        >
          {items.map((item) => (
            <SortableTab
              key={item.id}
              item={item}
              active={item.id === activeId}
              reorderable={onReorder !== undefined}
              onSelect={() => {
                onSelect(item.id);
              }}
              onClose={
                onClose
                  ? () => {
                      onClose(item.id);
                    }
                  : undefined
              }
              onKeyDown={handleKeyDown(item.id)}
            />
          ))}
        </div>
      </SortableContext>
    </DndContext>
  );
}
