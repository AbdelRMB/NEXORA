import type { ReactNode } from 'react'

/** The cable that leaves the window: one wire per section, which ends at its title. */
const colors = ['violet', 'amber', 'cyan', 'green', 'coral', 'violet', 'amber', 'fg']
const GAP = 9
const lane = (i: number) => (colors.length - 1 - i) * GAP + 3
const color = (i: number) => (colors[i] === 'fg' ? 'var(--color-fg)' : `var(--color-wire-${colors[i]})`)
const END = 92
const TITLE = 151

interface Props {
  id: string
  index: number
  title: string
  body?: string
  children: ReactNode
}

export function Section({ id, index, title, body, children }: Props) {
  const x = lane(index)
  const r = 22
  return (
    <section id={id} aria-labelledby={`${id}-title`} className="relative pt-24 lg:pt-32 lg:pl-[124px]">
      <div className="absolute inset-y-0 left-0 hidden w-[104px] lg:block" aria-hidden>
        {colors.map((_, i) =>
          i > index ? <span key={i} className="absolute inset-y-0 w-[5px]" style={{ left: lane(i) - 2.5, background: color(i) }} /> : null,
        )}
        <svg width={104} height={TITLE + 12} className="absolute top-0 left-0" fill="none">
          <path d={`M${x} 0V${TITLE - r}A${r} ${r} 0 0 0 ${x + r} ${TITLE}H${END}`} stroke={color(index)} strokeWidth={5} />
          <circle cx={END} cy={TITLE} r={7} fill="var(--color-page)" stroke={color(index)} strokeWidth={5} />
        </svg>
      </div>
      <h2 id={`${id}-title`} className="display max-w-[24ch] text-3xl leading-[1.15] text-balance md:text-[40px]">
        {title}
      </h2>
      {body && <p className="mt-4 max-w-[62ch] text-base leading-7 text-muted md:text-lg md:leading-8">{body}</p>}
      {children}
    </section>
  )
}
