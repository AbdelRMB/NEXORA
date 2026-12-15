import { useTranslation } from "react-i18next";

import { displaySequence } from "@/shared/shortcuts/keys";
import { cn } from "@/shared/ui/cn";

/** Named keys, with their translation key or symbol. */
const KEY_LABELS: Record<string, string> = {
  ctrl: "ui:keys.ctrl",
  alt: "ui:keys.alt",
  shift: "ui:keys.shift",
  escape: "ui:keys.escape",
  enter: "ui:keys.enter",
  " ": "ui:keys.space",
  delete: "ui:keys.delete",
  tab: "ui:keys.tab",
};
const SYMBOLS: Record<string, string> = {
  meta: "⌘",
  arrowup: "↑",
  arrowdown: "↓",
  arrowleft: "←",
  arrowright: "→",
  backspace: "⌫",
};

export function Kbd({ children, className }: { children: React.ReactNode; className?: string }) {
  return (
    <kbd
      className={cn(
        "border-border bg-bg-subtle text-muted inline-flex h-[18px] min-w-[18px] items-center justify-center rounded-sm border px-1 font-sans text-2xs leading-none",
        className,
      )}
    >
      {children}
    </kbd>
  );
}

/** Displays a shortcut such as "Mod+Shift+P" or a chord "Mod+K Mod+S". */
export function KbdSequence({ keys, className }: { keys: string; className?: string }) {
  const { t } = useTranslation();
  const label = (part: string) => {
    const key = KEY_LABELS[part];
    return key ? t(key) : (SYMBOLS[part] ?? part.toUpperCase());
  };
  return (
    <span className={cn("inline-flex items-center gap-1", className)}>
      {displaySequence(keys).map((combo, i) => (
        <span key={i} className="inline-flex items-center gap-0.5">
          {combo.map((part) => (
            <Kbd key={part}>{label(part)}</Kbd>
          ))}
        </span>
      ))}
    </span>
  );
}
