import { Star } from 'lucide-react'
import { useState } from 'react'

import { post } from '../api'
import type { Copy, Lang } from '../copy'
import { accountCopies, explain } from '../copy-account'
import { Problem } from './ui'

export interface Rated {
  id: string
  /** `tenths`: the average, 10 to 50. */
  rating: { tenths: number; count: number } | null
  /** What this account gave, 0 for nothing. */
  mine: number
  canRate: boolean
}

/** What the accounts think of an extension, and the stars to give one's own. */
export function Rating({ t, lang, name, rated }: { t: Copy['extensions']['rating']; lang: Lang; name: string; rated: Rated }) {
  const [rating, setRating] = useState(rated.rating)
  const [mine, setMine] = useState(rated.mine)
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState('')
  const give = async (stars: number) => {
    setBusy(true)
    setProblem('')
    try {
      const answer = await post<{ rating: Rated['rating'] }>(`extensions/${rated.id}/rating`, { stars })
      setRating(answer.rating)
      setMine(stars)
    } catch (e) {
      setProblem(explain(accountCopies[lang], e))
    }
    setBusy(false)
  }
  const average = rating && (rating.tenths / 10).toLocaleString(lang, { maximumFractionDigits: 1 })
  if (!rating && !rated.canRate) return null
  return (
    <div className="mt-2 text-sm">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-1">
        {rating && <span className="text-faint tabular-nums">{t.average(average!, rating.count)}</span>}
        {rated.canRate && (
          <div role="group" aria-label={t.yours(name)} className="-ml-1 flex items-center">
            {[1, 2, 3, 4, 5].map((n) => (
              <button
                key={n}
                type="button"
                disabled={busy}
                aria-label={t.stars(n)}
                aria-pressed={n === mine}
                onClick={() => void give(n === mine ? 0 : n)}
                className={`grid size-8 place-items-center rounded-lg transition-colors duration-150 hover:bg-raised ${n <= mine ? 'text-accent-fg' : 'text-faint hover:text-fg'}`}
              >
                <Star size={16} aria-hidden fill={n <= mine ? 'currentColor' : 'none'} />
              </button>
            ))}
            <span className="ml-2 text-faint">{mine ? t.given : t.give}</span>
          </div>
        )}
      </div>
      <Problem>{problem}</Problem>
    </div>
  )
}
