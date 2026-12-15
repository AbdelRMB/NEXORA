import { X } from "lucide-react";
import { AlertDialog, Dialog as DialogPrimitive } from "radix-ui";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";

import { Button, IconButton } from "@/shared/ui/Button";
import { cn } from "@/shared/ui/cn";
import { Input } from "@/shared/ui/Input";

const OVERLAY = "nx-fade-in fixed inset-0 z-(--nx-z-overlay) bg-black/50";
const CONTENT =
  "nx-pop-in fixed top-1/2 left-1/2 z-(--nx-z-modal) flex max-h-[85vh] w-[calc(100vw-2rem)] -translate-x-1/2 -translate-y-1/2 flex-col rounded-lg border border-border bg-bg-elevated text-fg shadow-lg focus:outline-none";

const SIZES = { sm: "max-w-[400px]", md: "max-w-[560px]", lg: "max-w-[760px]" } as const;

export interface DialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: ReactNode;
  description?: ReactNode;
  size?: keyof typeof SIZES;
  footer?: ReactNode;
  children?: ReactNode;
  className?: string;
}

/** Modal dialog: focus is trapped, Escape and the close button dismiss it. */
export function Dialog({
  open,
  onOpenChange,
  title,
  description,
  size = "md",
  footer,
  children,
  className,
}: DialogProps) {
  const { t } = useTranslation();
  return (
    <DialogPrimitive.Root open={open} onOpenChange={onOpenChange}>
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className={OVERLAY} />
        <DialogPrimitive.Content
          className={cn(CONTENT, SIZES[size], className)}
          {...(description ? {} : { "aria-describedby": undefined })}
        >
          <header className="flex items-start gap-3 px-4 pt-3.5 pb-2">
            <div className="min-w-0 flex-1">
              <DialogPrimitive.Title className="text-base font-semibold">
                {title}
              </DialogPrimitive.Title>
              {description && (
                <DialogPrimitive.Description className="text-muted mt-0.5 text-sm">
                  {description}
                </DialogPrimitive.Description>
              )}
            </div>
            <DialogPrimitive.Close asChild>
              <IconButton icon={X} size="xs" label={t("ui:dialog.close")} tooltip={false} />
            </DialogPrimitive.Close>
          </header>
          {children && <div className="min-h-0 flex-1 overflow-y-auto px-4 pb-4">{children}</div>}
          {footer && (
            <footer className="border-border flex justify-end gap-2 border-t px-4 py-2.5">
              {footer}
            </footer>
          )}
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}

export interface ConfirmDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: ReactNode;
  description?: ReactNode;
  /** What will happen, one item per consequence. */
  consequences?: readonly ReactNode[];
  confirmLabel: string;
  /** Text the user must type to enable the confirm button (e.g. a branch name). */
  confirmationText?: string;
  /** Destructive by default. */
  danger?: boolean;
  onConfirm: () => void | Promise<void>;
}

/** Confirmation before an irreversible operation. Cancel has the initial focus. */
export function ConfirmDialog({
  open,
  onOpenChange,
  title,
  description,
  consequences = [],
  confirmLabel,
  confirmationText,
  danger = true,
  onConfirm,
}: ConfirmDialogProps) {
  const { t } = useTranslation();
  const [typed, setTyped] = useState("");
  const [busy, setBusy] = useState(false);
  const blocked = confirmationText !== undefined && typed !== confirmationText;

  const change = (next: boolean) => {
    if (!next) setTyped("");
    onOpenChange(next);
  };

  const confirm = async () => {
    setBusy(true);
    try {
      await onConfirm();
      change(false);
    } finally {
      setBusy(false);
    }
  };

  return (
    <AlertDialog.Root open={open} onOpenChange={change}>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className={OVERLAY} />
        <AlertDialog.Content className={cn(CONTENT, SIZES.sm, "gap-3 p-4")}>
          <AlertDialog.Title className="text-base font-semibold">{title}</AlertDialog.Title>
          <AlertDialog.Description asChild>
            <div className="text-muted flex flex-col gap-2 text-sm">
              {description && <p>{description}</p>}
              {consequences.length > 0 && (
                <ul className="list-disc space-y-0.5 pl-5">
                  {consequences.map((item, i) => (
                    <li key={i}>{item}</li>
                  ))}
                </ul>
              )}
            </div>
          </AlertDialog.Description>
          {confirmationText !== undefined && (
            <label className="flex flex-col gap-1 text-xs">
              <span className="text-muted">
                {t("ui:confirm.typeToConfirm", { text: confirmationText })}
              </span>
              <Input
                value={typed}
                autoComplete="off"
                spellCheck={false}
                onChange={(event) => {
                  setTyped(event.target.value);
                }}
              />
            </label>
          )}
          <div className="mt-1 flex justify-end gap-2">
            <AlertDialog.Cancel asChild>
              <Button disabled={busy}>{t("ui:confirm.cancel")}</Button>
            </AlertDialog.Cancel>
            <Button
              variant={danger ? "danger" : "primary"}
              disabled={blocked}
              loading={busy}
              onClick={() => void confirm()}
            >
              {confirmLabel}
            </Button>
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}
