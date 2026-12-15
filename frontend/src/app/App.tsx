import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { ipc, type AppInfo } from "@/shared/lib/ipc";

type InfoState =
  | { status: "loading" }
  | { status: "ready"; info: AppInfo }
  | { status: "error" };

export function App() {
  const { t } = useTranslation();
  const [state, setState] = useState<InfoState>({ status: "loading" });

  useEffect(() => {
    let cancelled = false;
    ipc.app
      .info()
      .then((info) => {
        if (!cancelled) setState({ status: "ready", info });
      })
      .catch(() => {
        if (!cancelled) setState({ status: "error" });
      });
    return () => {
      cancelled = true;
    };
  }, []);

  return (
    <main className="shell">
      <h1>{t("app.name")}</h1>
      <p className="tagline">{t("app.tagline")}</p>
      {state.status === "loading" && <p className="meta">{t("app.loading")}</p>}
      {state.status === "error" && (
        <p className="meta error" role="alert">
          {t("app.loadError")}
        </p>
      )}
      {state.status === "ready" && (
        <p className="meta">
          {t("app.version", { version: state.info.version })}
          <br />
          {t("app.platform", {
            os: state.info.os,
            arch: state.info.arch,
            goVersion: state.info.goVersion,
          })}
        </p>
      )}
    </main>
  );
}
