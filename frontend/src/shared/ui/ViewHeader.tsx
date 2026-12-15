import type { ReactNode } from "react";

import { Icon, type LucideIcon } from "@/shared/ui/Icon";

export function ViewHeader({
  icon,
  title,
  description,
  actions,
}: {
  icon: LucideIcon;
  title: ReactNode;
  description?: ReactNode;
  actions?: ReactNode;
}) {
  return (
    <header className="border-border flex h-12 shrink-0 items-center gap-3 border-b px-4">
      <Icon icon={icon} size="md" className="text-muted" />
      <div className="min-w-0 flex-1">
        <h1 className="truncate text-base font-semibold">{title}</h1>
        {description && <p className="text-faint truncate text-xs">{description}</p>}
      </div>
      {actions}
    </header>
  );
}
