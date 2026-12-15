import { Construction } from "lucide-react";
import { useTranslation } from "react-i18next";

import { ViewHeader } from "@/app/views/ViewHeader";
import { EmptyState, type LucideIcon } from "@/shared/ui";

/** View of a module that is not built yet: says so instead of showing fake data. */
export function ModuleView({ icon, titleKey }: { icon: LucideIcon; titleKey: string }) {
  const { t } = useTranslation();
  const title = t(titleKey);
  return (
    <div className="flex h-full flex-col">
      <ViewHeader icon={icon} title={title} />
      <EmptyState
        icon={Construction}
        title={t("views:module.notAvailable", { module: title })}
        description={t("views:module.notAvailableDescription")}
        className="flex-1"
      />
    </div>
  );
}
