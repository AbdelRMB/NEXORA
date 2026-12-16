import { useVirtualizer } from "@tanstack/react-virtual";
import { ArrowDown, ArrowUp } from "lucide-react";
import {
  type KeyboardEvent,
  type MouseEvent,
  type PointerEvent,
  type ReactNode,
  useId,
  useMemo,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";

import { cn } from "@/shared/ui/cn";
import { Icon } from "@/shared/ui/Icon";
import { ContextMenu, type MenuEntry } from "@/shared/ui/Menu";

export interface Column<T> {
  id: string;
  header: string;
  /** Keeps the header for screen readers only (narrow icon columns). */
  hideHeader?: boolean;
  /** Initial width in pixels. */
  width: number;
  minWidth?: number;
  align?: "start" | "end";
  /** Makes the column sortable. */
  sortValue?: (row: T) => string | number;
  cell: (row: T) => ReactNode;
}

export interface SortState {
  columnId: string;
  direction: "asc" | "desc";
}

export interface DataListProps<T> {
  rows: readonly T[];
  columns: readonly Column<T>[];
  getRowId: (row: T) => string;
  /** Accessible name of the list. */
  label: string;
  selection?: ReadonlySet<string>;
  onSelectionChange?: (selection: Set<string>) => void;
  /** Enter or double click. */
  onActivate?: (row: T) => void;
  /**
   * Keys pressed on the active row, before the list handles them. Return
   * true when the key was handled.
   */
  onRowKeyDown?: (row: T, event: KeyboardEvent<HTMLDivElement>) => boolean;
  /** Right-click menu of a row (also the Menu key). */
  rowMenu?: (row: T) => readonly MenuEntry[];
  groupBy?: (row: T) => string;
  renderGroup?: (group: string, count: number) => ReactNode;
  defaultSort?: SortState;
  rowHeight?: number;
  empty?: ReactNode;
  className?: string;
}

type Item<T> =
  | { type: "group"; key: string; count: number }
  | { type: "row"; row: T; id: string; rowIndex: number };

const GROUP_HEIGHT = 26;
const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

function compare(a: string | number, b: string | number) {
  return typeof a === "number" && typeof b === "number"
    ? a - b
    : collator.compare(String(a), String(b));
}

/**
 * Virtualised list with columns: sorting, multiple selection (Ctrl, Shift),
 * keyboard navigation, resizable columns and grouping.
 */
export function DataList<T>({
  rows,
  columns,
  getRowId,
  label,
  selection = new Set<string>(),
  onSelectionChange,
  onActivate,
  onRowKeyDown,
  rowMenu,
  groupBy,
  renderGroup,
  defaultSort,
  rowHeight = 28,
  empty,
  className,
}: DataListProps<T>) {
  const { t } = useTranslation();
  const baseId = useId();
  const scrollRef = useRef<HTMLDivElement>(null);
  const [sort, setSort] = useState<SortState | undefined>(defaultSort);
  const [widths, setWidths] = useState<Record<string, number>>({});
  const [active, setActive] = useState(0);
  const anchor = useRef(0);

  const sorted = useMemo(() => {
    const column = columns.find((c) => c.id === sort?.columnId);
    const list = [...rows];
    if (column?.sortValue && sort) {
      const value = column.sortValue;
      const sign = sort.direction === "asc" ? 1 : -1;
      list.sort((a, b) => sign * compare(value(a), value(b)));
    }
    if (groupBy) {
      list.sort((a, b) => collator.compare(groupBy(a), groupBy(b)));
    }
    return list;
  }, [rows, columns, sort, groupBy]);

  const items = useMemo(() => {
    const result: Item<T>[] = [];
    const counts = new Map<string, number>();
    if (groupBy) {
      for (const row of sorted) {
        const group = groupBy(row);
        counts.set(group, (counts.get(group) ?? 0) + 1);
      }
    }
    let current: string | undefined;
    sorted.forEach((row, rowIndex) => {
      const group = groupBy?.(row);
      if (group !== undefined && group !== current) {
        current = group;
        result.push({ type: "group", key: group, count: counts.get(group) ?? 0 });
      }
      result.push({ type: "row", row, id: getRowId(row), rowIndex });
    });
    return result;
  }, [sorted, groupBy, getRowId]);

  const itemIndexOfRow = useMemo(() => {
    const map: number[] = [];
    items.forEach((item, i) => {
      if (item.type === "row") map[item.rowIndex] = i;
    });
    return map;
  }, [items]);

  // eslint-disable-next-line react-hooks/incompatible-library -- the component is not memoised by the compiler, which is intended for a virtualised list
  const virtualizer = useVirtualizer({
    count: items.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: (i) => (items[i]?.type === "group" ? GROUP_HEIGHT : rowHeight),
    overscan: 10,
    initialRect: { width: 800, height: 480 },
  });

  const widthOf = (column: Column<T>) => widths[column.id] ?? column.width;
  const rowIdOf = (index: number) => {
    const row = sorted[index];
    return row === undefined ? "" : getRowId(row);
  };
  const domId = (rowId: string) => `${baseId}-row-${rowId}`;

  const select = (index: number, mode: "single" | "toggle" | "range") => {
    if (!onSelectionChange) return;
    const id = rowIdOf(index);
    if (mode === "toggle") {
      const next = new Set(selection);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      anchor.current = index;
      onSelectionChange(next);
    } else if (mode === "range") {
      const [from, to] = [anchor.current, index].sort((a, b) => a - b) as [number, number];
      onSelectionChange(new Set(sorted.slice(from, to + 1).map(getRowId)));
    } else {
      anchor.current = index;
      onSelectionChange(new Set([id]));
    }
  };

  const moveTo = (index: number, extend: boolean) => {
    const clamped = Math.max(0, Math.min(sorted.length - 1, index));
    setActive(clamped);
    virtualizer.scrollToIndex(itemIndexOfRow[clamped] ?? 0);
    select(clamped, extend ? "range" : "single");
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (sorted.length === 0) return;
    const activeRow = sorted[active];
    if (activeRow !== undefined && onRowKeyDown?.(activeRow, event)) {
      event.preventDefault();
      return;
    }
    const page = Math.max(1, Math.floor((scrollRef.current?.clientHeight ?? 400) / rowHeight) - 1);
    const moves: Record<string, number> = {
      ArrowDown: active + 1,
      ArrowUp: active - 1,
      PageDown: active + page,
      PageUp: active - page,
      Home: 0,
      End: sorted.length - 1,
    };
    const target = moves[event.key];
    if (target !== undefined) {
      event.preventDefault();
      moveTo(target, event.shiftKey);
    } else if (event.key === " ") {
      event.preventDefault();
      select(active, "toggle");
    } else if (event.key === "Enter") {
      const row = sorted[active];
      if (row !== undefined) onActivate?.(row);
    } else if (event.key.toLowerCase() === "a" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      onSelectionChange?.(new Set(sorted.map(getRowId)));
    }
  };

  const handleRowClick = (event: MouseEvent, index: number) => {
    setActive(index);
    select(index, event.shiftKey ? "range" : event.ctrlKey || event.metaKey ? "toggle" : "single");
  };

  const toggleSort = (column: Column<T>) => {
    if (!column.sortValue) return;
    setSort((current) =>
      current?.columnId === column.id
        ? { columnId: column.id, direction: current.direction === "asc" ? "desc" : "asc" }
        : { columnId: column.id, direction: "asc" },
    );
  };

  const startResize = (event: PointerEvent, column: Column<T>) => {
    event.preventDefault();
    event.stopPropagation();
    const startX = event.clientX;
    const startWidth = widthOf(column);
    const onMove = (move: globalThis.PointerEvent) => {
      const width = Math.max(column.minWidth ?? 48, startWidth + move.clientX - startX);
      setWidths((current) => ({ ...current, [column.id]: width }));
    };
    const onUp = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  };

  const totalWidth = columns.reduce((sum, column) => sum + widthOf(column), 0);
  const activeId = rowIdOf(active);

  return (
    <div
      ref={scrollRef}
      role="grid"
      aria-label={label}
      aria-rowcount={sorted.length + 1}
      aria-multiselectable={onSelectionChange ? true : undefined}
      aria-activedescendant={sorted.length > 0 ? domId(activeId) : undefined}
      tabIndex={0}
      onKeyDown={handleKeyDown}
      className={cn("relative min-h-0 overflow-auto text-sm outline-none", className)}
    >
      <div
        role="row"
        aria-rowindex={1}
        className="border-border bg-bg-subtle sticky top-0 z-10 flex h-7 border-b"
        style={{ minWidth: totalWidth }}
      >
        {columns.map((column, i) => {
          const sorting = sort?.columnId === column.id ? sort.direction : undefined;
          return (
            <div
              key={column.id}
              role="columnheader"
              aria-sort={
                sorting === "asc" ? "ascending" : sorting === "desc" ? "descending" : undefined
              }
              className="text-faint relative flex shrink-0 items-center px-2 text-xs font-medium"
              style={{
                width: widthOf(column),
                ...(i === columns.length - 1 ? { flexGrow: 1 } : {}),
              }}
            >
              {column.sortValue ? (
                <button
                  type="button"
                  tabIndex={-1}
                  onClick={() => {
                    toggleSort(column);
                  }}
                  className={cn(
                    "hover:text-fg flex min-w-0 flex-1 items-center gap-1",
                    column.align === "end" && "justify-end",
                  )}
                >
                  <span className={column.hideHeader ? "sr-only" : "truncate"}>
                    {column.header}
                  </span>
                  {sorting && <Icon icon={sorting === "asc" ? ArrowUp : ArrowDown} size="xs" />}
                </button>
              ) : (
                <span className={column.hideHeader ? "sr-only" : "truncate"}>{column.header}</span>
              )}
              <span
                aria-hidden
                onPointerDown={(event) => {
                  startResize(event, column);
                }}
                className="hover:bg-accent absolute top-1 right-0 bottom-1 w-1 cursor-col-resize rounded-full"
              />
            </div>
          );
        })}
      </div>
      {sorted.length === 0 ? (
        (empty ?? <p className="text-faint p-4 text-center text-sm">{t("ui:dataList.empty")}</p>)
      ) : (
        <div
          className="relative"
          style={{ height: virtualizer.getTotalSize(), minWidth: totalWidth }}
        >
          {virtualizer.getVirtualItems().map((virtual) => {
            const item = items[virtual.index];
            if (!item) return null;
            const style = {
              transform: `translateY(${String(virtual.start)}px)`,
              height: virtual.size,
            };
            if (item.type === "group") {
              return (
                <div
                  key={`group-${item.key}`}
                  role="row"
                  style={style}
                  className="bg-bg text-muted absolute inset-x-0 top-0 flex items-center px-2 text-xs font-medium"
                >
                  <div role="gridcell" aria-colspan={columns.length}>
                    {renderGroup ? renderGroup(item.key, item.count) : item.key}
                  </div>
                </div>
              );
            }
            const selected = selection.has(item.id);
            const rowElement = (
              <div
                key={item.id}
                id={domId(item.id)}
                role="row"
                aria-rowindex={item.rowIndex + 2}
                aria-selected={onSelectionChange ? selected : undefined}
                style={style}
                onClick={(event) => {
                  handleRowClick(event, item.rowIndex);
                }}
                onDoubleClick={() => onActivate?.(item.row)}
                onContextMenu={() => {
                  setActive(item.rowIndex);
                  if (!selected) select(item.rowIndex, "single");
                }}
                className={cn(
                  "absolute inset-x-0 top-0 flex cursor-default items-center",
                  selected ? "bg-accent-subtle" : "hover:bg-surface-hover",
                  item.rowIndex === active && "shadow-[inset_2px_0_0_var(--nx-accent)]",
                )}
              >
                {columns.map((column, i) => (
                  <div
                    key={column.id}
                    role="gridcell"
                    className={cn(
                      "shrink-0 truncate px-2",
                      column.align === "end" && "text-right tabular-nums",
                    )}
                    style={{
                      width: widthOf(column),
                      ...(i === columns.length - 1 ? { flexGrow: 1 } : {}),
                    }}
                  >
                    {column.cell(item.row)}
                  </div>
                ))}
              </div>
            );
            const menu = rowMenu?.(item.row);
            if (!menu || menu.length === 0) return rowElement;
            return (
              <ContextMenu key={item.id} items={menu}>
                {rowElement}
              </ContextMenu>
            );
          })}
        </div>
      )}
    </div>
  );
}
