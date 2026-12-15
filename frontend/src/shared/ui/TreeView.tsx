import { useVirtualizer } from "@tanstack/react-virtual";
import { ChevronRight } from "lucide-react";
import { type KeyboardEvent, useCallback, useId, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { cn } from "@/shared/ui/cn";
import { Spinner } from "@/shared/ui/feedback";
import { Icon, type LucideIcon } from "@/shared/ui/Icon";

export interface TreeNode {
  id: string;
  label: string;
  icon?: LucideIcon;
  /** Known children. Omit and set `hasChildren` to load them lazily. */
  children?: readonly TreeNode[];
  hasChildren?: boolean;
}

export interface TreeViewProps {
  roots: readonly TreeNode[];
  label: string;
  /** Loads the children of a node the first time it is expanded. */
  loadChildren?: (node: TreeNode) => Promise<readonly TreeNode[]>;
  selectedId?: string | undefined;
  onSelect?: (node: TreeNode) => void;
  /** Enter or double click. */
  onActivate?: (node: TreeNode) => void;
  defaultExpanded?: readonly string[];
  rowHeight?: number;
  className?: string;
}

type Loaded = readonly TreeNode[] | "loading" | "error";

interface Row {
  node: TreeNode;
  depth: number;
  parentId: string | undefined;
  expandable: boolean;
  expanded: boolean;
  state: "ready" | "loading" | "error";
  posInSet: number;
  setSize: number;
}

/** Virtualised tree with lazy loading and full keyboard navigation (WAI-ARIA tree). */
export function TreeView({
  roots,
  label,
  loadChildren,
  selectedId,
  onSelect,
  onActivate,
  defaultExpanded = [],
  rowHeight = 24,
  className,
}: TreeViewProps) {
  const { t } = useTranslation();
  const baseId = useId();
  const scrollRef = useRef<HTMLDivElement>(null);
  const [expanded, setExpanded] = useState<ReadonlySet<string>>(() => new Set(defaultExpanded));
  const [loaded, setLoaded] = useState<ReadonlyMap<string, Loaded>>(new Map());
  const [focused, setFocused] = useState<string | undefined>(roots[0]?.id);

  const childrenOf = useCallback(
    (node: TreeNode): Loaded | undefined => node.children ?? loaded.get(node.id),
    [loaded],
  );

  const rows = useMemo(() => {
    const result: Row[] = [];
    const walk = (nodes: readonly TreeNode[], depth: number, parentId: string | undefined) => {
      nodes.forEach((node, i) => {
        const children = childrenOf(node);
        const expandable = node.children ? node.children.length > 0 : node.hasChildren === true;
        const isOpen = expandable && expanded.has(node.id);
        result.push({
          node,
          depth,
          parentId,
          expandable,
          expanded: isOpen,
          state: children === "loading" ? "loading" : children === "error" ? "error" : "ready",
          posInSet: i + 1,
          setSize: nodes.length,
        });
        if (isOpen && Array.isArray(children)) {
          walk(children as readonly TreeNode[], depth + 1, node.id);
        }
      });
    };
    walk(roots, 1, undefined);
    return result;
  }, [roots, expanded, childrenOf]);

  // eslint-disable-next-line react-hooks/incompatible-library -- the component is not memoised by the compiler, which is intended for a virtualised list
  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => rowHeight,
    overscan: 12,
    initialRect: { width: 300, height: 480 },
  });

  const load = (node: TreeNode) => {
    if (node.children || !loadChildren) return;
    const state = loaded.get(node.id);
    if (state !== undefined && state !== "error") return;
    setLoaded((current) => new Map(current).set(node.id, "loading"));
    loadChildren(node).then(
      (children) => {
        setLoaded((current) => new Map(current).set(node.id, children));
      },
      () => {
        setLoaded((current) => new Map(current).set(node.id, "error"));
      },
    );
  };

  const setOpen = (row: Row, open: boolean) => {
    if (!row.expandable) return;
    if (open) load(row.node);
    setExpanded((current) => {
      const next = new Set(current);
      if (open) next.add(row.node.id);
      else next.delete(row.node.id);
      return next;
    });
  };

  const focusIndex = (index: number) => {
    const row = rows[Math.max(0, Math.min(rows.length - 1, index))];
    if (!row) return;
    setFocused(row.node.id);
    virtualizer.scrollToIndex(rows.indexOf(row));
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const index = Math.max(
      0,
      rows.findIndex((r) => r.node.id === focused),
    );
    const row = rows[index];
    if (!row) return;
    let handled = true;
    switch (event.key) {
      case "ArrowDown":
        focusIndex(index + 1);
        break;
      case "ArrowUp":
        focusIndex(index - 1);
        break;
      case "Home":
        focusIndex(0);
        break;
      case "End":
        focusIndex(rows.length - 1);
        break;
      case "ArrowRight":
        if (row.expandable && !row.expanded) setOpen(row, true);
        else if (row.expanded) focusIndex(index + 1);
        break;
      case "ArrowLeft":
        if (row.expanded) setOpen(row, false);
        else if (row.parentId) focusIndex(rows.findIndex((r) => r.node.id === row.parentId));
        break;
      case " ":
        onSelect?.(row.node);
        break;
      case "Enter":
        onSelect?.(row.node);
        onActivate?.(row.node);
        break;
      default:
        handled = false;
    }
    if (handled) event.preventDefault();
  };

  const domId = (id: string) => `${baseId}-node-${id}`;

  return (
    <div
      ref={scrollRef}
      role="tree"
      aria-label={label}
      tabIndex={0}
      aria-activedescendant={focused ? domId(focused) : undefined}
      onKeyDown={handleKeyDown}
      className={cn("relative min-h-0 overflow-auto text-sm outline-none", className)}
    >
      <div className="relative" style={{ height: virtualizer.getTotalSize() }}>
        {virtualizer.getVirtualItems().map((virtual) => {
          const row = rows[virtual.index];
          if (!row) return null;
          const { node } = row;
          return (
            <div
              key={node.id}
              id={domId(node.id)}
              role="treeitem"
              aria-level={row.depth}
              aria-posinset={row.posInSet}
              aria-setsize={row.setSize}
              aria-expanded={row.expandable ? row.expanded : undefined}
              aria-selected={node.id === selectedId}
              aria-busy={row.state === "loading" || undefined}
              onClick={() => {
                setFocused(node.id);
                onSelect?.(node);
                if (row.expandable) setOpen(row, !row.expanded);
              }}
              onDoubleClick={() => onActivate?.(node)}
              style={{
                transform: `translateY(${String(virtual.start)}px)`,
                height: virtual.size,
                paddingLeft: (row.depth - 1) * 12 + 4,
              }}
              className={cn(
                "absolute inset-x-0 top-0 flex cursor-default items-center gap-1 pr-2",
                node.id === selectedId
                  ? "bg-accent-subtle text-fg"
                  : "text-muted hover:bg-surface-hover hover:text-fg",
                node.id === focused && "shadow-[inset_0_0_0_1px_var(--nx-focus-ring)]",
              )}
            >
              <span className="flex size-4 items-center justify-center">
                {row.state === "loading" ? (
                  <Spinner size="xs" />
                ) : (
                  row.expandable && (
                    <Icon
                      icon={ChevronRight}
                      size="xs"
                      className={cn(
                        "transition-transform duration-fast",
                        row.expanded && "rotate-90",
                      )}
                    />
                  )
                )}
              </span>
              {node.icon && <Icon icon={node.icon} size="sm" />}
              <span className="truncate">{node.label}</span>
              {row.state === "error" && (
                <span className="text-danger ml-auto text-xs">{t("ui:tree.loadError")}</span>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}
