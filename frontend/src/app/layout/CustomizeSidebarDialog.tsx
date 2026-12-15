import {
  closestCenter,
  DndContext,
  type DragEndEvent,
  KeyboardSensor,
  PointerSensor,
  useSensor,
  useSensors,
} from "@dnd-kit/core";
import { restrictToVerticalAxis } from "@dnd-kit/modifiers";
import {
  SortableContext,
  sortableKeyboardCoordinates,
  useSortable,
  verticalListSortingStrategy,
} from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { GripVertical } from "lucide-react";
import { useTranslation } from "react-i18next";

import { useShellDialog, useSidebar } from "@/app/layout/layout-store";
import { NAV_ITEMS, type NavItem } from "@/app/layout/nav";
import { Button, cn, Dialog, Icon, Switch } from "@/shared/ui";

function Row({ item }: { item: NavItem }) {
  const { t } = useTranslation();
  const hidden = useSidebar((state) => state.hidden.includes(item.id));
  const setHidden = useSidebar((state) => state.setHidden);
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
    id: item.id,
  });
  const label = t(item.labelKey);
  return (
    <li
      ref={setNodeRef}
      style={{ transform: CSS.Translate.toString(transform), transition }}
      className={cn(
        "border-border bg-bg-elevated flex h-9 items-center gap-2 rounded-md border px-1.5",
        isDragging && "relative z-10 shadow-md",
      )}
    >
      <button
        type="button"
        {...attributes}
        {...listeners}
        aria-label={t("shell:customizeSidebar.move", { item: label })}
        className="text-faint hover:text-fg cursor-grab rounded-sm p-0.5 active:cursor-grabbing"
      >
        <Icon icon={GripVertical} size="sm" />
      </button>
      <Icon icon={item.icon} size="sm" className="text-muted" />
      <div className="flex-1">
        <Switch
          label={label}
          checked={!hidden}
          disabled={item.locked === true}
          onCheckedChange={(visible) => {
            setHidden(item.id, !visible);
          }}
        />
      </div>
    </li>
  );
}

/** Reorder (drag, or Space then arrows) and hide sidebar entries. */
export function CustomizeSidebarDialog() {
  const { t } = useTranslation();
  const open = useShellDialog((state) => state.open === "customizeSidebar");
  const setOpen = useShellDialog((state) => state.setOpen);
  const order = useSidebar((state) => state.order);
  const setOrder = useSidebar((state) => state.setOrder);
  const reset = useSidebar((state) => state.reset);
  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 4 } }),
    useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
  );

  const onDragEnd = ({ active, over }: DragEndEvent) => {
    if (!over || active.id === over.id) return;
    const next = [...order];
    const from = next.indexOf(String(active.id));
    const to = next.indexOf(String(over.id));
    next.splice(to, 0, ...next.splice(from, 1));
    setOrder(next);
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        setOpen(next ? "customizeSidebar" : null);
      }}
      title={t("shell:customizeSidebar.title")}
      description={t("shell:customizeSidebar.description")}
      size="sm"
      footer={
        <>
          <Button variant="ghost" onClick={reset} className="mr-auto">
            {t("shell:customizeSidebar.reset")}
          </Button>
          <Button
            variant="primary"
            onClick={() => {
              setOpen(null);
            }}
          >
            {t("shell:customizeSidebar.done")}
          </Button>
        </>
      }
    >
      <DndContext
        sensors={sensors}
        collisionDetection={closestCenter}
        modifiers={[restrictToVerticalAxis]}
        onDragEnd={onDragEnd}
      >
        <SortableContext items={order} strategy={verticalListSortingStrategy}>
          <ul className="flex flex-col gap-1">
            {order.map((id) => {
              const item = NAV_ITEMS.find((entry) => entry.id === id);
              return item ? <Row key={id} item={item} /> : null;
            })}
          </ul>
        </SortableContext>
      </DndContext>
    </Dialog>
  );
}
