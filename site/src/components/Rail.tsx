import { type ReactNode, useEffect, useRef } from 'react'

/** The page read as a branch: a line that fills as the sections go by. */
export function Rail({ children }: { children: ReactNode }) {
  const root = useRef<HTMLDivElement>(null)
  const fill = useRef<HTMLDivElement>(null)
  useEffect(() => {
    let frame = 0
    const draw = () => {
      frame = 0
      if (!root.current || !fill.current) return
      const box = root.current.getBoundingClientRect()
      const done = (window.innerHeight * 0.5 - box.top) / box.height
      fill.current.style.transform = `scaleY(${Math.min(1, Math.max(0, done))})`
    }
    const ask = () => {
      frame ||= requestAnimationFrame(draw)
    }
    draw()
    window.addEventListener('scroll', ask, { passive: true })
    window.addEventListener('resize', ask)
    return () => {
      cancelAnimationFrame(frame)
      window.removeEventListener('scroll', ask)
      window.removeEventListener('resize', ask)
    }
  }, [])
  return (
    <div ref={root} className="relative lg:pl-16">
      <div className="absolute top-0 bottom-0 left-[7px] hidden w-0.5 bg-line lg:block" aria-hidden>
        <div ref={fill} className="h-full w-full origin-top bg-accent" style={{ transform: 'scaleY(0)' }} />
      </div>
      {children}
    </div>
  )
}

export function Section({ id, title, body, children }: { id: string; title: string; body?: string; children: ReactNode }) {
  return (
    <section id={id} aria-labelledby={`${id}-title`} className="relative pt-24 lg:pt-32">
      <Node />
      <h2 id={`${id}-title`} className="max-w-[22ch] text-3xl leading-[1.15] font-medium tracking-[-0.02em] text-balance md:text-[40px]">
        {title}
      </h2>
      {body && <p className="mt-4 max-w-[62ch] text-base leading-7 text-muted md:text-lg">{body}</p>}
      {children}
    </section>
  )
}

export const Node = () => (
  <span
    aria-hidden
    className="absolute -left-16 mt-3.5 hidden size-4 rounded-full border-2 border-fg bg-page lg:block"
  />
)
