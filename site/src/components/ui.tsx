import type { ButtonHTMLAttributes, InputHTMLAttributes, ReactNode } from 'react'

const looks = {
  primary: 'bg-accent text-white hover:bg-accent-hover disabled:bg-active disabled:text-faint',
  plain: 'border border-line-strong bg-raised hover:bg-active disabled:text-faint',
  danger: 'border border-line-strong bg-raised text-deleted hover:bg-active disabled:text-faint',
}

export const buttonLook = (look: keyof typeof looks) =>
  `inline-flex h-10 items-center justify-center gap-2 rounded-lg px-4 text-sm font-medium transition-colors duration-150 ${looks[look]}`

export const Button = ({ look = 'plain', ...rest }: ButtonHTMLAttributes<HTMLButtonElement> & { look?: keyof typeof looks }) => (
  <button type="button" {...rest} className={buttonLook(look)} />
)

const box = 'w-full rounded-lg border border-line-strong bg-raised px-3 text-base placeholder:text-faint md:text-sm'

interface FieldProps extends InputHTMLAttributes<HTMLInputElement> {
  label: string
  hint?: string
}
export const Field = ({ label, hint, ...rest }: FieldProps) => (
  <label className="block">
    <span className="text-sm font-medium">{label}</span>
    <input {...rest} className={`${box} mt-2 h-10`} />
    {hint && <span className="mt-2 block text-sm leading-6 text-muted">{hint}</span>}
  </label>
)

export const Area = ({ label, value, onChange, max = 1000 }: { label: string; value: string; onChange: (v: string) => void; max?: number }) => (
  <label className="block">
    <span className="text-sm font-medium">{label}</span>
    <textarea value={value} maxLength={max} rows={3} onChange={(e) => onChange(e.target.value)} className={`${box} mt-2 py-2 leading-6`} />
  </label>
)

export const Tabs = <T extends string>({ label, tabs, value, onPick }: { label: string; tabs: [T, string][]; value: T; onPick: (t: T) => void }) => (
  <div role="group" aria-label={label} className="flex gap-1 overflow-x-auto border-b border-line pb-3">
    {tabs.map(([id, name]) => (
      <button
        key={id}
        type="button"
        aria-pressed={id === value}
        onClick={() => onPick(id)}
        className={`h-9 shrink-0 rounded-lg px-3 text-sm transition-colors duration-150 ${id === value ? 'bg-active text-fg' : 'text-muted hover:bg-raised hover:text-fg'}`}
      >
        {name}
      </button>
    ))}
  </div>
)

export const Problem = ({ children }: { children?: ReactNode }) =>
  children ? (
    <p role="alert" className="text-sm leading-6 text-deleted">
      {children}
    </p>
  ) : null
