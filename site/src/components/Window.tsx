import { Minus, Square, X } from 'lucide-react'
import type { ReactNode } from 'react'

/** The frame of a NEXORA window. */
export function Window({ title, label, children }: { title: string; label?: string; children: ReactNode }) {
  return (
    <div
      role={label ? 'group' : undefined}
      aria-label={label}
      className="overflow-hidden rounded-xl border border-line-strong/70 bg-page text-[13px] leading-5 shadow-[0_24px_64px_rgba(0,0,0,0.45)]"
    >
      <div className="flex h-9 items-center gap-2 border-b border-line bg-subtle pl-3 text-xs text-muted">
        <img src="/icon.svg" alt="" width={16} height={16} />
        {title}
        <div className="ml-auto flex text-faint" aria-hidden>
          {[Minus, Square, X].map((Icon, i) => (
            <span key={i} className="grid h-9 w-10 place-items-center">
              <Icon size={i === 1 ? 11 : 14} strokeWidth={1.5} />
            </span>
          ))}
        </div>
      </div>
      {children}
    </div>
  )
}
