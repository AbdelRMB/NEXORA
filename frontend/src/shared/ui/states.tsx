import { ChevronRight, TriangleExclamationPoint, WifiOff } from "lucide-react";
import { Collapsible } from "radix-ui";
import { type ReactNode, useCallback, useSyncExternalStore } from "react";
import { useTranslation } from "react-i18next";

import { toAppError } from "@/shared/lib/errors";
import { Button } from "@/shared/ui/Button";
import { cn } from "@/shared/ui/cn";
import { Icon, type LucideIcon } from "@/shared/ui/Icon";
import { toast } from "@/shared/ui/toast-store";

export interface EmptyStateProps {
  icon: LucideIcon;
  title: ReactNode;
  description?: ReactNode;
  action?: ReactNode;
  className?: string;
}

export function EmptyState({ icon, title, description, action, className }: EmptyStateProps) {
  return (
    <div
      className={cn("flex flex-col items-center justify-center gap-2 p-8 text-center", className)}
    >
      <div className="border-border bg-bg-subtle text-faint mb-1 rounded-lg border p-2.5">
        <Icon icon={icon} size="lg" />
      </div>
      <p className="text-fg text-sm font-medium">{title}</p>
      {description && <p className="text-muted max-w-sm text-sm">{description}</p>}
      {action && <div className="mt-2">{action}</div>}
    </div>
  );
}

/** Parameters the backend sends as text but the messages count (plurals). */
const NUMERIC_PARAMS = ["commits", "count", "limit"];

function numericParams(params: Readonly<Record<string, unknown>>): Record<string, unknown> {
  const out: Record<string, unknown> = { ...params };
  for (const key of NUMERIC_PARAMS) {
    const value = params[key];
    if (typeof value === "string" && /^\d+$/.test(value)) out[key] = Number(value);
  }
  return out;
}

/** Translated message of any error: backend errors carry a code. */
export function useErrorMessage() {
  const { t } = useTranslation();
  return useCallback(
    (error: unknown) => {
      const appError = toAppError(error);
      try {
        return t(`common:errors.${appError.code}`, {
          ...numericParams(appError.params),
          defaultValue: t("common:errors.UNKNOWN"),
        });
      } catch {
        // A message argument the backend did not send.
        return t("common:errors.UNKNOWN");
      }
    },
    [t],
  );
}

/**
 * Returns the default handler of an operation that failed: a persistent
 * error toast with the translated message. Errors shown inline (forms,
 * views) use ErrorState or useErrorMessage instead.
 */
export function useAppErrorHandler() {
  const message = useErrorMessage();
  return useCallback(
    (error: unknown) => {
      if (toAppError(error).code === "CANCELLED") return;
      toast.error(message(error));
    },
    [message],
  );
}

export interface ErrorStateProps {
  error: unknown;
  title?: ReactNode;
  onRetry?: () => void;
  className?: string;
}

/** Error with a "Retry" action and collapsible technical details. */
export function ErrorState({ error, title, onRetry, className }: ErrorStateProps) {
  const { t } = useTranslation();
  const message = useErrorMessage();
  const appError = toAppError(error);
  const cause = appError.cause instanceof Error ? appError.cause.message : undefined;
  return (
    <div
      role="alert"
      className={cn("flex flex-col items-center justify-center gap-2 p-8 text-center", className)}
    >
      <Icon icon={TriangleExclamationPoint} size="lg" className="text-danger" />
      <p className="text-fg text-sm font-medium">{title ?? t("ui:errorState.title")}</p>
      <p className="text-muted max-w-sm text-sm">{message(error)}</p>
      {onRetry && (
        <Button size="sm" onClick={onRetry} className="mt-1">
          {t("ui:errorState.retry")}
        </Button>
      )}
      <Collapsible.Root className="mt-1 flex flex-col items-center">
        <Collapsible.Trigger className="group text-faint hover:text-muted flex items-center gap-1 text-xs">
          <Icon
            icon={ChevronRight}
            size="xs"
            className="transition-transform duration-fast group-data-[state=open]:rotate-90"
          />
          {t("ui:errorState.details")}
        </Collapsible.Trigger>
        <Collapsible.Content>
          <pre
            data-selectable
            className="border-border bg-bg-subtle text-muted mt-2 max-w-md overflow-x-auto rounded-md border p-2 text-left font-mono text-2xs"
          >
            {[appError.code, cause].filter(Boolean).join("\n")}
          </pre>
        </Collapsible.Content>
      </Collapsible.Root>
    </div>
  );
}

function subscribeOnline(callback: () => void) {
  window.addEventListener("online", callback);
  window.addEventListener("offline", callback);
  return () => {
    window.removeEventListener("online", callback);
    window.removeEventListener("offline", callback);
  };
}

export function useOnline(): boolean {
  return useSyncExternalStore(subscribeOnline, () => navigator.onLine);
}

/** Shown while the network is unavailable (GitHub and updates need it). */
export function OfflineBanner() {
  const { t } = useTranslation();
  if (useOnline()) {
    return null;
  }
  return (
    <div
      role="status"
      className="bg-warning/15 text-warning flex h-6 shrink-0 items-center justify-center gap-2 text-xs"
    >
      <Icon icon={WifiOff} size="xs" />
      {t("ui:offline.message")}
    </div>
  );
}
