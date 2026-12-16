import { GitPullRequest, LogOut, RefreshCw, ShieldCheck } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { useFormat } from "@/shared/i18n/format";
import { ipc } from "@/shared/lib/ipc";
import {
  Avatar,
  Badge,
  Button,
  Checkbox,
  ConfirmDialog,
  ProgressBar,
  RelativeTime,
  toast,
} from "@/shared/ui";

import { useConnectDialog } from "../auth/ConnectDialog";
import { useExternalLink } from "../ExternalLink";
import { useGitHubMutation, useGitHubStatus } from "../hooks";

/** Where the user revokes the authorisation of NEXORA on GitHub. */
export const REVOKE_URL = "https://github.com/settings/applications";
const TOKENS_URL = "https://github.com/settings/tokens";

/** Account, permissions, quota and disconnection (Settings › GitHub). */
export function GitHubAccountPanel() {
  const { t } = useTranslation();
  const format = useFormat();
  const status = useGitHubStatus();
  const connect = useConnectDialog((s) => s.show);
  const openLink = useExternalLink((s) => s.open);
  const [loggingOut, setLoggingOut] = useState(false);
  const [extra, setExtra] = useState<string[]>([]);
  const refreshAll = useGitHubMutation(() => ipc.github.refreshAll(), {
    onSuccess: () => toast.info(t("github:settings.refreshStarted")),
  });
  const logout = useGitHubMutation(() => ipc.github.logout());
  const s = status.data;
  const account = s?.account ?? null;
  if (!s) return null;
  if (!account) {
    return (
      <div className="flex flex-col items-start gap-3">
        <p className="text-muted text-sm">{t("github:settings.notConnected")}</p>
        <Button
          variant="primary"
          icon={GitPullRequest}
          onClick={() => {
            connect();
          }}
        >
          {t("github:settings.connect")}
        </Button>
        {!s.deviceFlow && <p className="text-faint text-xs">{t("github:settings.tokenOnly")}</p>}
      </div>
    );
  }
  const granted = account.scopes ?? [];
  const missing = (s.extraScopes ?? []).filter((scope) => !granted.includes(scope));
  return (
    <div className="flex flex-col gap-5">
      <div className="flex items-center gap-3">
        <Avatar name={account.login} src={account.avatarUrl} size={40} />
        <div className="flex min-w-0 flex-col">
          <span className="font-semibold" data-selectable>
            {account.name || account.login}
          </span>
          <span className="text-muted text-sm" data-selectable>
            @{account.login} · {t(`github:settings.method.${account.method}`)}
          </span>
        </div>
        {account.status === "expired" ? (
          <Badge tone="danger">{t("github:settings.expired")}</Badge>
        ) : !s.online ? (
          <Badge tone="warning">{t("github:settings.offline")}</Badge>
        ) : (
          <Badge tone="success">{t("github:settings.connected")}</Badge>
        )}
        <span className="flex-1" />
        {account.status === "expired" && (
          <Button
            variant="primary"
            onClick={() => {
              connect();
            }}
          >
            {t("github:settings.reconnect")}
          </Button>
        )}
        <Button
          variant="ghost"
          icon={LogOut}
          onClick={() => {
            setLoggingOut(true);
          }}
        >
          {t("github:settings.logout")}
        </Button>
      </div>
      <p className="text-faint text-xs">
        {t("github:settings.checked")} <RelativeTime date={account.checkedAt} />
      </p>

      <section className="flex flex-col gap-2">
        <h3 className="text-sm font-semibold">{t("github:settings.permissions")}</h3>
        <div className="flex flex-wrap gap-1">
          {granted.length === 0 ? (
            <span className="text-faint text-xs">{t("github:settings.fineGrained")}</span>
          ) : (
            granted.map((scope) => (
              <Badge key={scope} tone="info">
                <ShieldCheck aria-hidden className="size-3" />
                {scope}
              </Badge>
            ))
          )}
        </div>
        {account.method === "device" && missing.length > 0 && (
          <div className="flex flex-col gap-1.5">
            <p className="text-muted text-xs">{t("github:settings.moreIntro")}</p>
            <div className="flex flex-wrap gap-x-4 gap-y-1">
              {missing.map((scope) => (
                <Checkbox
                  key={scope}
                  checked={extra.includes(scope)}
                  onCheckedChange={(on) => {
                    setExtra(on ? [...extra, scope] : extra.filter((x) => x !== scope));
                  }}
                  label={t(`github:scopes.${scope.replace(":", "_")}`, { defaultValue: scope })}
                />
              ))}
            </div>
            <Button
              size="sm"
              variant="secondary"
              className="self-start"
              disabled={extra.length === 0}
              onClick={() => {
                connect(extra);
              }}
            >
              {t("github:settings.grant")}
            </Button>
          </div>
        )}
        {account.method === "pat" && (
          <button
            type="button"
            className="text-accent self-start text-xs hover:underline"
            onClick={() => {
              openLink(TOKENS_URL);
            }}
          >
            {t("github:settings.manageTokens")}
          </button>
        )}
      </section>

      <section className="flex flex-col gap-2">
        <h3 className="text-sm font-semibold">{t("github:settings.quota")}</h3>
        {s.rate.limit > 0 ? (
          <>
            <ProgressBar
              value={s.rate.remaining}
              max={s.rate.limit}
              label={t("github:settings.quota")}
              className="max-w-sm"
            />
            <p className="text-muted text-xs">
              {t("github:settings.quotaLeft", { remaining: s.rate.remaining, limit: s.rate.limit })}{" "}
              {t("github:settings.quotaReset", { when: format.relative(s.rate.reset) })}
            </p>
          </>
        ) : (
          <p className="text-faint text-xs">{t("github:settings.quotaUnknown")}</p>
        )}
        <Button
          size="sm"
          variant="secondary"
          icon={RefreshCw}
          className="self-start"
          loading={refreshAll.isPending}
          onClick={() => {
            refreshAll.mutate();
          }}
        >
          {t("github:settings.refreshAll")}
        </Button>
      </section>

      <ConfirmDialog
        open={loggingOut}
        onOpenChange={setLoggingOut}
        title={t("github:settings.logoutTitle")}
        consequences={[
          t("github:settings.logoutToken"),
          t("github:settings.logoutCache"),
          t("github:settings.logoutRevoke"),
        ]}
        confirmLabel={t("github:settings.logout")}
        onConfirm={async () => {
          await logout.mutateAsync();
          openLink(REVOKE_URL);
        }}
      />
    </div>
  );
}
