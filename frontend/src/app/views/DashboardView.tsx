import { useQuery } from "@tanstack/react-query";
import { Command, Keyboard, LayoutDashboard, Settings } from "lucide-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { useShellDialog } from "@/app/layout/layout-store";
import { ViewHeader } from "@/app/views/ViewHeader";
import { usePalette } from "@/features/search";
import { ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { useShortcutKeys } from "@/shared/shortcuts";
import { Button, ErrorState, KbdSequence, Skeleton } from "@/shared/ui";

function Card({ title, children }: { title: ReactNode; children: ReactNode }) {
  return (
    <section className="border-border bg-bg-subtle rounded-lg border">
      <h2 className="border-border text-muted border-b px-3 py-2 text-xs font-semibold">{title}</h2>
      <div className="p-3">{children}</div>
    </section>
  );
}

function BuildInfo() {
  const { t } = useTranslation();
  const info = useQuery({ queryKey: queryKeys.app.info(), queryFn: ipc.app.info });
  if (info.isPending) {
    return <Skeleton className="h-16" />;
  }
  if (info.isError) {
    return (
      <ErrorState
        error={info.error}
        title={t("views:dashboard.buildError")}
        onRetry={() => void info.refetch()}
        className="p-2"
      />
    );
  }
  const rows = [
    [t("views:dashboard.version"), info.data.version],
    [t("views:dashboard.commit"), info.data.commit],
    [t("views:dashboard.platform"), `${info.data.os} · ${info.data.arch} · ${info.data.goVersion}`],
  ] as const;
  return (
    <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-sm">
      {rows.map(([label, value]) => (
        <div key={label} className="contents">
          <dt className="text-faint">{label}</dt>
          <dd className="font-mono text-xs leading-5" data-selectable>
            {value}
          </dd>
        </div>
      ))}
    </dl>
  );
}

export function DashboardView() {
  const { t } = useTranslation();
  const openPalette = usePalette((state) => state.setOpen);
  const openDialog = useShellDialog((state) => state.setOpen);
  const paletteKeys = useShortcutKeys("palette.open");
  const helpKeys = useShortcutKeys("shortcuts.help");
  return (
    <div className="flex h-full flex-col">
      <ViewHeader
        icon={LayoutDashboard}
        title={t("shell:nav.dashboard")}
        description={t("views:dashboard.description")}
      />
      <div className="grid gap-3 p-4 lg:grid-cols-2">
        <Card title={t("views:dashboard.gettingStarted")}>
          <ul className="flex flex-col gap-2 text-sm">
            <li className="flex items-center justify-between gap-3">
              <Button
                variant="ghost"
                size="sm"
                icon={Command}
                onClick={() => {
                  openPalette(true);
                }}
              >
                {t("commands:palette.open")}
              </Button>
              {paletteKeys && <KbdSequence keys={paletteKeys} />}
            </li>
            <li className="flex items-center justify-between gap-3">
              <Button
                variant="ghost"
                size="sm"
                icon={Keyboard}
                onClick={() => {
                  openDialog("shortcuts");
                }}
              >
                {t("commands:shortcuts.help")}
              </Button>
              {helpKeys && <KbdSequence keys={helpKeys} />}
            </li>
            <li>
              <Button
                variant="ghost"
                size="sm"
                icon={Settings}
                onClick={() => {
                  openDialog("customizeSidebar");
                }}
              >
                {t("commands:layout.customizeSidebar")}
              </Button>
            </li>
          </ul>
        </Card>
        <Card title={t("views:dashboard.build")}>
          <BuildInfo />
        </Card>
      </div>
    </div>
  );
}
