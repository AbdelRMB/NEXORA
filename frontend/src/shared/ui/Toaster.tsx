import { CircleCheck, CircleX, Info, X } from "lucide-react";
import { Toast as ToastPrimitive } from "radix-ui";
import { useTranslation } from "react-i18next";

import { cn } from "@/shared/ui/cn";
import { ProgressBar, Spinner } from "@/shared/ui/feedback";
import { Icon } from "@/shared/ui/Icon";
import { type ToastItem, useToasts } from "@/shared/ui/toast-store";

const DURATION_MS = 5000;

function ToastIcon({ tone }: { tone: ToastItem["tone"] }) {
  switch (tone) {
    case "success":
      return <Icon icon={CircleCheck} className="text-success" />;
    case "error":
      return <Icon icon={CircleX} className="text-danger" />;
    case "info":
      return <Icon icon={Info} className="text-info" />;
    case "progress":
      return <Spinner size="md" />;
  }
}

/** Renders the toasts of the store. Mounted once by the application shell. */
export function Toaster() {
  const { t } = useTranslation();
  const toasts = useToasts((state) => state.toasts);
  const dismiss = useToasts((state) => state.dismiss);
  return (
    <ToastPrimitive.Provider swipeDirection="right" label={t("ui:toast.region")}>
      {toasts.map((item) => (
        <ToastPrimitive.Root
          key={item.id}
          type={item.tone === "error" ? "foreground" : "background"}
          duration={item.persistent ? Number.POSITIVE_INFINITY : DURATION_MS}
          onOpenChange={(open) => {
            if (!open) dismiss(item.id);
          }}
          className={cn(
            "nx-pop-in border-border bg-bg-elevated flex w-80 gap-2.5 rounded-lg border p-3 shadow-lg",
            item.tone === "error" && "border-danger/40",
          )}
        >
          <ToastIcon tone={item.tone} />
          <div className="flex min-w-0 flex-1 flex-col gap-1">
            <ToastPrimitive.Title className="text-sm font-medium">
              {item.title}
            </ToastPrimitive.Title>
            {item.description && (
              <ToastPrimitive.Description className="text-muted text-xs" data-selectable>
                {item.description}
              </ToastPrimitive.Description>
            )}
            {item.tone === "progress" && (
              <ProgressBar value={item.progress ?? null} label={item.title} className="mt-1" />
            )}
            {item.action && (
              <ToastPrimitive.Action
                altText={item.action.label}
                onClick={item.action.onClick}
                className="text-accent-text self-start text-xs font-medium hover:underline"
              >
                {item.action.label}
              </ToastPrimitive.Action>
            )}
          </div>
          <ToastPrimitive.Close
            aria-label={t("ui:toast.dismiss")}
            className="text-faint hover:text-fg self-start rounded-sm"
          >
            <Icon icon={X} size="sm" />
          </ToastPrimitive.Close>
        </ToastPrimitive.Root>
      ))}
      <ToastPrimitive.Viewport className="fixed right-3 bottom-8 z-(--nx-z-toast) flex flex-col gap-2 outline-none" />
    </ToastPrimitive.Provider>
  );
}
