import { Command } from "cmdk";
import { Check, ChevronDown, X } from "lucide-react";
import { Popover, Select as SelectPrimitive } from "radix-ui";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import type { ChoiceOption } from "@/shared/ui/choice";
import { cn } from "@/shared/ui/cn";
import { Icon } from "@/shared/ui/Icon";
import { FIELD_CLASSES } from "@/shared/ui/Input";

export const POPOVER_CLASSES =
  "nx-pop-in z-(--nx-z-dropdown) rounded-lg border border-border bg-bg-elevated p-1 text-sm text-fg shadow-lg";
const OPTION_CLASSES =
  "flex h-7 cursor-default select-none items-center gap-2 rounded-sm px-2 outline-none data-[disabled=true]:opacity-50 data-[disabled]:opacity-50 data-[highlighted]:bg-surface-hover data-[selected=true]:bg-surface-hover";
const TRIGGER_CLASSES = cn(
  FIELD_CLASSES,
  "flex h-7 items-center gap-2 px-2 text-left data-[placeholder]:text-faint",
);

export interface SelectProps<T extends string> {
  value: T | undefined;
  onValueChange: (value: T) => void;
  options: readonly ChoiceOption<T>[];
  label: string;
  placeholder?: string;
  id?: string;
  className?: string;
  disabled?: boolean;
}

export function Select<T extends string>({
  value,
  onValueChange,
  options,
  label,
  placeholder,
  id,
  className,
  disabled = false,
}: SelectProps<T>) {
  return (
    <SelectPrimitive.Root
      {...(value !== undefined ? { value } : {})}
      onValueChange={(next) => {
        onValueChange(next as T);
      }}
      disabled={disabled}
    >
      <SelectPrimitive.Trigger
        aria-label={label}
        {...(id ? { id } : {})}
        className={cn(TRIGGER_CLASSES, className)}
      >
        <span className="min-w-0 flex-1 truncate">
          <SelectPrimitive.Value placeholder={placeholder} />
        </span>
        <SelectPrimitive.Icon>
          <Icon icon={ChevronDown} size="sm" className="text-faint" />
        </SelectPrimitive.Icon>
      </SelectPrimitive.Trigger>
      <SelectPrimitive.Portal>
        <SelectPrimitive.Content
          position="popper"
          sideOffset={4}
          className={cn(POPOVER_CLASSES, "max-h-72 min-w-(--radix-select-trigger-width)")}
        >
          <SelectPrimitive.Viewport>
            {options.map((option) => (
              <SelectPrimitive.Item
                key={option.value}
                value={option.value}
                disabled={option.disabled === true}
                className={OPTION_CLASSES}
              >
                {option.icon && <Icon icon={option.icon} size="sm" className="text-muted" />}
                <SelectPrimitive.ItemText>{option.label}</SelectPrimitive.ItemText>
                <SelectPrimitive.ItemIndicator className="ml-auto">
                  <Icon icon={Check} size="sm" />
                </SelectPrimitive.ItemIndicator>
              </SelectPrimitive.Item>
            ))}
          </SelectPrimitive.Viewport>
        </SelectPrimitive.Content>
      </SelectPrimitive.Portal>
    </SelectPrimitive.Root>
  );
}

function OptionList<T extends string>({
  options,
  isSelected,
  onSelect,
}: {
  options: readonly ChoiceOption<T>[];
  isSelected: (value: T) => boolean;
  onSelect: (value: T) => void;
}) {
  const { t } = useTranslation();
  return (
    <Command loop className="flex flex-col">
      <Command.Input
        placeholder={t("ui:combobox.search")}
        className={cn(FIELD_CLASSES, "mb-1 h-7 px-2")}
      />
      <Command.List className="max-h-64 overflow-y-auto">
        <Command.Empty className="text-faint px-2 py-1.5 text-xs">
          {t("ui:combobox.empty")}
        </Command.Empty>
        {options.map((option) => (
          <Command.Item
            key={option.value}
            value={option.value}
            keywords={[option.label]}
            disabled={option.disabled === true}
            onSelect={() => {
              onSelect(option.value);
            }}
            className={OPTION_CLASSES}
          >
            {option.icon && <Icon icon={option.icon} size="sm" className="text-muted" />}
            <span className="truncate">{option.label}</span>
            {isSelected(option.value) && <Icon icon={Check} size="sm" className="ml-auto" />}
          </Command.Item>
        ))}
      </Command.List>
    </Command>
  );
}

export type ComboboxProps<T extends string> = SelectProps<T>;

/** A select with a search field, for long lists. */
export function Combobox<T extends string>({
  value,
  onValueChange,
  options,
  label,
  placeholder,
  id,
  className,
  disabled = false,
}: ComboboxProps<T>) {
  const [open, setOpen] = useState(false);
  const selected = options.find((option) => option.value === value);
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger
        aria-label={label}
        role="combobox"
        aria-expanded={open}
        disabled={disabled}
        {...(id ? { id } : {})}
        {...(selected ? {} : { "data-placeholder": "" })}
        className={cn(TRIGGER_CLASSES, className)}
      >
        <span className="min-w-0 flex-1 truncate">{selected?.label ?? placeholder}</span>
        <Icon icon={ChevronDown} size="sm" className="text-faint" />
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          align="start"
          sideOffset={4}
          className={cn(POPOVER_CLASSES, "w-(--radix-popover-trigger-width) min-w-56")}
        >
          <OptionList
            options={options}
            isSelected={(v) => v === value}
            onSelect={(v) => {
              onValueChange(v);
              setOpen(false);
            }}
          />
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

export interface MultiSelectProps<T extends string> {
  values: readonly T[];
  onValuesChange: (values: T[]) => void;
  options: readonly ChoiceOption<T>[];
  label: string;
  placeholder?: string;
  className?: string;
}

/** Several values, shown as removable tags. */
export function MultiSelect<T extends string>({
  values,
  onValuesChange,
  options,
  label,
  placeholder,
  className,
}: MultiSelectProps<T>) {
  const { t } = useTranslation();
  const toggle = (value: T) => {
    onValuesChange(values.includes(value) ? values.filter((v) => v !== value) : [...values, value]);
  };
  const selected = options.filter((option) => values.includes(option.value));
  return (
    <div
      className={cn(
        FIELD_CLASSES,
        "flex min-h-7 flex-wrap items-center gap-1 px-1 py-0.5",
        className,
      )}
    >
      {selected.map((option) => (
        <span
          key={option.value}
          className="bg-surface inline-flex h-5 items-center gap-1 rounded-sm pr-0.5 pl-1.5 text-xs"
        >
          {option.label}
          <button
            type="button"
            aria-label={t("ui:multiSelect.remove", { label: option.label })}
            onClick={() => {
              toggle(option.value);
            }}
            className="text-faint hover:text-fg rounded-sm"
          >
            <Icon icon={X} size="xs" />
          </button>
        </span>
      ))}
      <Popover.Root>
        <Popover.Trigger
          aria-label={label}
          className="text-faint hover:text-fg flex h-5 flex-1 items-center gap-1 px-1 text-left text-xs"
        >
          {selected.length === 0 && <span className="flex-1">{placeholder}</span>}
          <Icon icon={ChevronDown} size="sm" className="ml-auto" />
        </Popover.Trigger>
        <Popover.Portal>
          <Popover.Content align="start" sideOffset={4} className={cn(POPOVER_CLASSES, "w-64")}>
            <OptionList
              options={options}
              isSelected={(v) => values.includes(v)}
              onSelect={toggle}
            />
          </Popover.Content>
        </Popover.Portal>
      </Popover.Root>
    </div>
  );
}
