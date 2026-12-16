import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Copy, ExternalLink, KeyRound } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { create } from "zustand";

import { type GitHubDevice, ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import {
  Button,
  Dialog,
  Field,
  Input,
  SegmentedControl,
  toast,
  useErrorMessage,
} from "@/shared/ui";

import { useGitHubStatus } from "../hooks";

/** Opens the connection dialog, with scopes a feature needs. */
export const useConnectDialog = create<{
  open: boolean;
  extraScopes: string[];
  show: (extra?: string[]) => void;
  hide: () => void;
}>((set) => ({
  open: false,
  extraScopes: [],
  show: (extra = []) => {
    set({ open: true, extraScopes: extra });
  },
  hide: () => {
    set({ open: false, extraScopes: [] });
  },
}));

function Countdown({ until }: { until: number }) {
  const { t } = useTranslation();
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = setInterval(() => {
      setNow(Date.now());
    }, 1000);
    return () => {
      clearInterval(timer);
    };
  }, []);
  const seconds = Math.max(0, Math.round((until - now) / 1000));
  return (
    <span className="text-muted text-xs" aria-live="off">
      {t("github:connect.expiresIn", {
        time: `${String(Math.floor(seconds / 60))}:${String(seconds % 60).padStart(2, "0")}`,
      })}
    </span>
  );
}

/** Device flow: the code to enter on github.com, then the wait. */
function DeviceTab({ extraScopes, onDone }: { extraScopes: string[]; onDone: () => void }) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const errorMessage = useErrorMessage();
  const [device, setDevice] = useState<GitHubDevice | null>(null);
  const current = useRef<string | null>(null);
  const start = useMutation({
    mutationFn: () => ipc.github.deviceStart(extraScopes),
    onSuccess: (d) => {
      setDevice(d);
      current.current = d.id;
      void ipc.github
        .deviceWait(d.id)
        .then((account) => {
          toast.success(t("github:connect.connected", { login: account.login }));
          void queryClient.invalidateQueries({ queryKey: queryKeys.github.all });
          onDone();
        })
        .catch((error: unknown) => {
          if (current.current !== d.id) return;
          setDevice(null);
          current.current = null;
          start.reset();
          toast.error(errorMessage(error));
        });
    },
  });
  useEffect(
    () => () => {
      if (current.current) void ipc.github.deviceCancel(current.current);
    },
    [],
  );
  if (!device) {
    return (
      <div className="flex flex-col gap-3">
        <p className="text-muted text-sm">{t("github:connect.deviceIntro")}</p>
        {start.error && (
          <p role="alert" className="text-danger text-sm">
            {errorMessage(start.error)}
          </p>
        )}
        <Button
          variant="primary"
          className="self-start"
          loading={start.isPending}
          onClick={() => {
            start.mutate();
          }}
        >
          {t("github:connect.start")}
        </Button>
      </div>
    );
  }
  return (
    <div className="flex flex-col items-center gap-3 py-2">
      <p className="text-muted text-sm">{t("github:connect.enterCode")}</p>
      <output
        aria-label={t("github:connect.code")}
        className="font-mono text-3xl font-semibold tracking-widest"
        data-selectable
      >
        {device.userCode}
      </output>
      <Button
        variant="primary"
        icon={Copy}
        onClick={() => {
          void ipc.clipboard
            .writeText(device.userCode)
            .then(() => ipc.browser.openURL(device.verificationUri));
        }}
      >
        {t("github:connect.copyAndOpen")}
        <ExternalLink aria-hidden className="size-3.5" />
      </Button>
      <p className="text-faint text-xs">{t("github:connect.waiting")}</p>
      <Countdown until={device.expiresAt} />
    </div>
  );
}

/** Personal access token: entered masked, checked by GitHub. */
function TokenTab({ onDone }: { onDone: () => void }) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const errorMessage = useErrorMessage();
  const [token, setToken] = useState("");
  const login = useMutation({
    mutationFn: () => ipc.github.loginWithToken(token),
    onSuccess: (account) => {
      setToken("");
      toast.success(t("github:connect.connected", { login: account.login }));
      void queryClient.invalidateQueries({ queryKey: queryKeys.github.all });
      onDone();
    },
  });
  return (
    <form
      className="flex flex-col gap-3"
      onSubmit={(event) => {
        event.preventDefault();
        login.mutate();
      }}
    >
      <p className="text-muted text-sm">{t("github:connect.tokenIntro")}</p>
      <Field
        label={t("github:connect.token")}
        {...(login.error ? { error: errorMessage(login.error) } : {})}
      >
        {(props) => (
          <Input
            {...props}
            type="password"
            autoComplete="off"
            spellCheck={false}
            maxLength={512}
            value={token}
            onChange={(event) => {
              setToken(event.target.value.trim());
            }}
          />
        )}
      </Field>
      <Button
        type="submit"
        variant="primary"
        icon={KeyRound}
        className="self-start"
        disabled={token === ""}
        loading={login.isPending}
      >
        {t("github:connect.check")}
      </Button>
    </form>
  );
}

/** Mounted once by the shell. */
export function ConnectDialog() {
  const { t } = useTranslation();
  const open = useConnectDialog((s) => s.open);
  const extraScopes = useConnectDialog((s) => s.extraScopes);
  const hide = useConnectDialog((s) => s.hide);
  const status = useGitHubStatus();
  const deviceFlow = status.data?.deviceFlow ?? false;
  const [method, setMethod] = useState<"device" | "token">("device");
  const shown = deviceFlow ? method : "token";
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) hide();
      }}
      size="sm"
      title={t("github:connect.title")}
      description={
        extraScopes.length > 0
          ? t("github:connect.extra", { scopes: extraScopes.join(", ") })
          : t("github:connect.description")
      }
    >
      <div className="flex flex-col gap-4">
        {deviceFlow && (
          <SegmentedControl
            label={t("github:connect.method")}
            value={method}
            onValueChange={setMethod}
            options={[
              { value: "device", label: t("github:connect.browser") },
              { value: "token", label: t("github:connect.tokenMethod") },
            ]}
          />
        )}
        {open && shown === "device" && <DeviceTab extraScopes={extraScopes} onDone={hide} />}
        {open && shown === "token" && <TokenTab onDone={hide} />}
      </div>
    </Dialog>
  );
}
