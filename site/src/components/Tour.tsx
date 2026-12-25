import { useState } from 'react'

import type { Copy, Lang } from '../copy'

/** Real screens of the application, taken on made-up projects by `cargo xtask screenshots`. */
export function Tour({ t, lang }: { t: Copy['tour']; lang: Lang }) {
  const [index, setIndex] = useState(0)
  const shot = t.shots[index]
  return (
    <div className="mt-10">
      <div role="group" aria-label={t.label} className="flex gap-1 overflow-x-auto">
        {t.shots.map((s, i) => (
          <button
            key={s.id}
            type="button"
            aria-pressed={i === index}
            onClick={() => setIndex(i)}
            className={`h-10 shrink-0 rounded-lg px-4 text-sm transition-colors duration-150 ${
              i === index ? 'bg-active text-fg' : 'text-muted hover:bg-raised hover:text-fg'
            }`}
          >
            {s.name}
          </button>
        ))}
      </div>
      <p className="mt-4 max-w-[72ch] leading-7 text-muted md:min-h-14">{shot.text}</p>
      <div className="mt-6 aspect-[4/3] overflow-hidden rounded-xl border border-line-strong/70 bg-subtle md:aspect-[1600/841]">
        <img
          key={shot.id}
          src={`/app/${shot.id}-${lang}.webp`}
          alt={`${shot.name}. ${shot.text}`}
          width={1600}
          height={841}
          loading="lazy"
          className={`size-full object-cover ${shot.id === 'palette' ? 'object-top' : 'object-left-top'}`}
        />
      </div>
      <p className="mt-6 leading-7 text-muted">{t.also}</p>
    </div>
  )
}
