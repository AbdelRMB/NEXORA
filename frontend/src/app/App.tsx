import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";

import { ipc } from "@/shared/lib/ipc";

export function App() {
  const { t } = useTranslation();
  const info = useQuery({ queryKey: ["app", "info"], queryFn: ipc.app.info });

  return (
    <main className="bg-surface text-fg flex h-full flex-col justify-center px-16">
      <h1 className="text-3xl font-semibold">{t("app.name")}</h1>
      <p className="text-muted mt-2 mb-8">{t("app.tagline")}</p>
      <div className="text-subtle text-[13px] leading-relaxed">
        {info.isPending && <p>{t("app.loading")}</p>}
        {info.isError && (
          <p className="text-danger" role="alert">
            {t("app.loadError")}
          </p>
        )}
        {info.isSuccess && (
          <p>
            {t("app.version", { version: info.data.version })}
            <br />
            {t("app.platform", {
              os: info.data.os,
              arch: info.data.arch,
              goVersion: info.data.goVersion,
            })}
          </p>
        )}
      </div>
    </main>
  );
}
