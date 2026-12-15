import { Minus, Plus, Search, X } from "lucide-react";
import {
  type InputHTMLAttributes,
  type KeyboardEvent,
  type ReactNode,
  type Ref,
  type TextareaHTMLAttributes,
  useId,
} from "react";
import { useTranslation } from "react-i18next";

import { IconButton } from "@/shared/ui/Button";
import { cn } from "@/shared/ui/cn";
import { Icon } from "@/shared/ui/Icon";

export const FIELD_CLASSES =
  "w-full rounded-md border border-border bg-bg-subtle text-sm text-fg placeholder:text-faint transition-colors duration-fast hover:border-border-strong focus:border-accent focus:outline-none focus-visible:outline-none focus:ring-2 focus:ring-focus disabled:cursor-not-allowed disabled:opacity-50 aria-[invalid=true]:border-danger";

export interface InputProps extends InputHTMLAttributes<HTMLInputElement> {
  ref?: Ref<HTMLInputElement>;
}

export function Input({ className, type = "text", ...props }: InputProps) {
  return <input type={type} className={cn(FIELD_CLASSES, "h-7 px-2", className)} {...props} />;
}

export interface TextareaProps extends TextareaHTMLAttributes<HTMLTextAreaElement> {
  ref?: Ref<HTMLTextAreaElement>;
}

export function Textarea({ className, rows = 4, ...props }: TextareaProps) {
  return (
    <textarea
      rows={rows}
      className={cn(FIELD_CLASSES, "resize-y px-2 py-1.5 leading-5", className)}
      {...props}
    />
  );
}

export interface SearchInputProps extends Omit<
  InputProps,
  "value" | "onChange" | "type" | "defaultValue"
> {
  value: string;
  onValueChange: (value: string) => void;
}

/** Search field: Escape clears a non-empty value, then lets the key through. */
export function SearchInput({
  value,
  onValueChange,
  className,
  onKeyDown,
  ...props
}: SearchInputProps) {
  const { t } = useTranslation();
  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Escape" && value) {
      event.stopPropagation();
      event.preventDefault();
      onValueChange("");
    }
    onKeyDown?.(event);
  };
  return (
    <div className={cn("relative flex items-center", className)}>
      <Icon icon={Search} size="sm" className="text-faint pointer-events-none absolute left-2" />
      <input
        type="search"
        value={value}
        onChange={(event) => {
          onValueChange(event.target.value);
        }}
        onKeyDown={handleKeyDown}
        className={cn(FIELD_CLASSES, "h-7 pr-7 pl-7 [&::-webkit-search-cancel-button]:hidden")}
        {...props}
      />
      {value && (
        <IconButton
          icon={X}
          size="xs"
          label={t("ui:searchInput.clear")}
          tooltip={false}
          className="absolute right-0.5"
          onClick={() => {
            onValueChange("");
          }}
        />
      )}
    </div>
  );
}

export interface NumberInputProps extends Omit<
  InputProps,
  "value" | "onChange" | "type" | "min" | "max" | "step" | "defaultValue"
> {
  value: number | null;
  onValueChange: (value: number | null) => void;
  min?: number;
  max?: number;
  step?: number;
}

export function NumberInput({
  value,
  onValueChange,
  min = Number.NEGATIVE_INFINITY,
  max = Number.POSITIVE_INFINITY,
  step = 1,
  className,
  disabled,
  ...props
}: NumberInputProps) {
  const { t } = useTranslation();
  const clamp = (n: number) => Math.min(max, Math.max(min, n));
  const stepBy = (direction: 1 | -1) => {
    onValueChange(clamp((value ?? 0) + direction * step));
  };
  return (
    <div className={cn("relative flex items-center", className)}>
      <input
        type="number"
        inputMode="decimal"
        value={value ?? ""}
        min={Number.isFinite(min) ? min : undefined}
        max={Number.isFinite(max) ? max : undefined}
        step={step}
        disabled={disabled}
        onChange={(event) => {
          const raw = event.target.value;
          onValueChange(raw === "" ? null : Number(raw));
        }}
        onBlur={() => {
          if (value !== null) onValueChange(clamp(value));
        }}
        className={cn(
          FIELD_CLASSES,
          "h-7 pr-14 pl-2 tabular-nums [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none",
        )}
        {...props}
      />
      <div className="absolute right-0.5 flex">
        <IconButton
          icon={Minus}
          size="xs"
          tabIndex={-1}
          tooltip={false}
          label={t("ui:numberInput.decrement")}
          disabled={disabled === true || (value ?? 0) <= min}
          onClick={() => {
            stepBy(-1);
          }}
        />
        <IconButton
          icon={Plus}
          size="xs"
          tabIndex={-1}
          tooltip={false}
          label={t("ui:numberInput.increment")}
          disabled={disabled === true || (value ?? 0) >= max}
          onClick={() => {
            stepBy(1);
          }}
        />
      </div>
    </div>
  );
}

export interface FieldControlProps {
  id: string;
  "aria-describedby"?: string;
  "aria-invalid"?: boolean;
}

export interface FieldProps {
  label: ReactNode;
  description?: ReactNode;
  error?: ReactNode;
  children: (control: FieldControlProps) => ReactNode;
  className?: string;
}

/** Label, help text and error wired to the control by id. */
export function Field({ label, description, error, children, className }: FieldProps) {
  const id = useId();
  const describedBy = [description && `${id}-description`, error && `${id}-error`]
    .filter(Boolean)
    .join(" ");
  return (
    <div className={cn("flex flex-col gap-1", className)}>
      <label htmlFor={id} className="text-fg text-xs font-medium">
        {label}
      </label>
      {children({
        id,
        ...(describedBy ? { "aria-describedby": describedBy } : {}),
        ...(error ? { "aria-invalid": true } : {}),
      })}
      {description && (
        <p id={`${id}-description`} className="text-faint text-xs">
          {description}
        </p>
      )}
      {error && (
        <p id={`${id}-error`} className="text-danger text-xs">
          {error}
        </p>
      )}
    </div>
  );
}
