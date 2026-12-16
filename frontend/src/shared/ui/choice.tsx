import { Check } from "lucide-react";
import {
  Checkbox as CheckboxPrimitive,
  RadioGroup as RadioPrimitive,
  Slider as SliderPrimitive,
  Switch as SwitchPrimitive,
  ToggleGroup,
} from "radix-ui";
import { type ReactNode, useId } from "react";

import { cn } from "@/shared/ui/cn";
import { Icon, type LucideIcon } from "@/shared/ui/Icon";

export interface CheckboxProps {
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
  label: ReactNode;
  disabled?: boolean;
}

export function Checkbox({ checked, onCheckedChange, label, disabled = false }: CheckboxProps) {
  const id = useId();
  return (
    <div className="flex items-center gap-2">
      <CheckboxPrimitive.Root
        id={id}
        checked={checked}
        disabled={disabled}
        onCheckedChange={(value) => {
          onCheckedChange(value === true);
        }}
        className="border-border-strong bg-bg-subtle data-[state=checked]:border-accent data-[state=checked]:bg-accent text-accent-fg flex size-4 shrink-0 items-center justify-center rounded-sm border disabled:opacity-50"
      >
        <CheckboxPrimitive.Indicator>
          <Icon icon={Check} size="xs" />
        </CheckboxPrimitive.Indicator>
      </CheckboxPrimitive.Root>
      <label htmlFor={id} className="text-sm">
        {label}
      </label>
    </div>
  );
}

export interface ChoiceOption<T extends string> {
  value: T;
  label: string;
  icon?: LucideIcon;
  disabled?: boolean;
}

export interface RadioGroupProps<T extends string> {
  value: T;
  onValueChange: (value: T) => void;
  options: readonly ChoiceOption<T>[];
  label: string;
}

export function RadioGroup<T extends string>({
  value,
  onValueChange,
  options,
  label,
}: RadioGroupProps<T>) {
  const id = useId();
  return (
    <RadioPrimitive.Root
      value={value}
      onValueChange={(next) => {
        onValueChange(next as T);
      }}
      aria-label={label}
      className="flex flex-col gap-1.5"
    >
      {options.map((option) => (
        <div key={option.value} className="flex items-center gap-2">
          <RadioPrimitive.Item
            id={`${id}-${option.value}`}
            value={option.value}
            disabled={option.disabled === true}
            className="border-border-strong bg-bg-subtle data-[state=checked]:border-accent flex size-4 items-center justify-center rounded-full border disabled:opacity-50"
          >
            <RadioPrimitive.Indicator className="bg-accent size-2 rounded-full" />
          </RadioPrimitive.Item>
          <label htmlFor={`${id}-${option.value}`} className="text-sm">
            {option.label}
          </label>
        </div>
      ))}
    </RadioPrimitive.Root>
  );
}

export interface SwitchProps {
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
  label: ReactNode;
  description?: ReactNode;
  disabled?: boolean;
  /** Keeps the label for screen readers only (the row already shows it). */
  hideLabel?: boolean;
}

export function Switch({
  checked,
  onCheckedChange,
  label,
  description,
  disabled = false,
  hideLabel = false,
}: SwitchProps) {
  const id = useId();
  return (
    <div className="flex items-center justify-between gap-4">
      <div className={hideLabel ? "sr-only" : "flex flex-col"}>
        <label htmlFor={id} className="text-sm">
          {label}
        </label>
        {description && <span className="text-faint text-xs">{description}</span>}
      </div>
      <SwitchPrimitive.Root
        id={id}
        checked={checked}
        disabled={disabled}
        onCheckedChange={onCheckedChange}
        className="bg-border-strong data-[state=checked]:bg-accent relative inline-flex h-4 w-7 shrink-0 items-center rounded-full transition-colors duration-fast disabled:opacity-50"
      >
        <SwitchPrimitive.Thumb className="block size-3 translate-x-0.5 rounded-full bg-white shadow-sm transition-transform duration-fast data-[state=checked]:translate-x-3.5" />
      </SwitchPrimitive.Root>
    </div>
  );
}

export interface SliderProps {
  value: number;
  onValueChange: (value: number) => void;
  min?: number;
  max?: number;
  step?: number;
  label: string;
  disabled?: boolean;
}

export function Slider({
  value,
  onValueChange,
  min = 0,
  max = 100,
  step = 1,
  label,
  disabled = false,
}: SliderProps) {
  return (
    <SliderPrimitive.Root
      value={[value]}
      min={min}
      max={max}
      step={step}
      disabled={disabled}
      onValueChange={([next]) => {
        if (next !== undefined) onValueChange(next);
      }}
      className="relative flex h-4 w-full touch-none items-center select-none data-[disabled]:opacity-50"
    >
      <SliderPrimitive.Track className="bg-surface relative h-1 grow rounded-full">
        <SliderPrimitive.Range className="bg-accent absolute h-full rounded-full" />
      </SliderPrimitive.Track>
      <SliderPrimitive.Thumb
        aria-label={label}
        className="border-accent bg-bg-elevated block size-3.5 rounded-full border-2 shadow-sm"
      />
    </SliderPrimitive.Root>
  );
}

export interface SegmentedControlProps<T extends string> {
  value: T;
  onValueChange: (value: T) => void;
  options: readonly ChoiceOption<T>[];
  label: string;
  size?: "xs" | "sm";
}

/** A row of mutually exclusive buttons (arrow keys move between them). */
export function SegmentedControl<T extends string>({
  value,
  onValueChange,
  options,
  label,
  size = "sm",
}: SegmentedControlProps<T>) {
  return (
    <ToggleGroup.Root
      type="single"
      value={value}
      onValueChange={(next) => {
        if (next) onValueChange(next as T);
      }}
      aria-label={label}
      className="border-border bg-bg-subtle inline-flex rounded-md border p-0.5"
    >
      {options.map((option) => (
        <ToggleGroup.Item
          key={option.value}
          value={option.value}
          disabled={option.disabled === true}
          className={cn(
            "text-muted hover:text-fg data-[state=on]:bg-surface data-[state=on]:text-fg inline-flex items-center gap-1.5 rounded-sm px-2 font-medium transition-colors duration-fast data-[state=on]:shadow-sm",
            size === "xs" ? "h-5 text-xs" : "h-6 text-sm",
          )}
        >
          {option.icon && <Icon icon={option.icon} size="sm" />}
          {option.label}
        </ToggleGroup.Item>
      ))}
    </ToggleGroup.Root>
  );
}
