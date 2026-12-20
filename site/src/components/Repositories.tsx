import { useState } from 'react'

import type { Copy } from '../copy'

interface Row {
  name: string
  place: string
  branch: string
  ahead?: number
  behind?: number
  dirty?: number
}

const rows: Row[] = [
  { name: 'atelier-nord/boutique-web', place: 'C:\\travail', branch: 'feat/panier', ahead: 2, dirty: 3 },
  { name: 'atelier-nord/api-commandes', place: 'C:\\travail', branch: 'main', dirty: 2 },
  { name: 'ines-moreau/carnet-mobile', place: 'D:\\perso', branch: 'main', behind: 4, dirty: 1 },
  { name: 'ines-moreau/blog', place: 'D:\\perso', branch: 'main' },
  { name: 'studio-kern/vitrine', place: 'E:\\clients', branch: 'refonte', behind: 1 },
  { name: 'studio-kern/outils-internes', place: 'E:\\clients', branch: 'main', ahead: 1 },
  { name: 'ines-moreau/jeu-2d', place: 'D:\\archives', branch: 'prototype', ahead: 6 },
]

const filters = ['all', 'ahead', 'behind', 'dirty'] as const
type Filter = (typeof filters)[number]

const keep = (row: Row, f: Filter) => f === 'all' || (row[f] ?? 0) > 0

export function Repositories({ t }: { t: Copy['repositories'] }) {
  const [filter, setFilter] = useState<Filter>('all')
  return (
    <div className="mt-10">
      <div className="flex flex-wrap gap-2" role="group" aria-label={t.filterLabel}>
        {filters.map((f) => (
          <button
            key={f}
            type="button"
            aria-pressed={filter === f}
            onClick={() => setFilter(f)}
            className={`flex h-9 items-center gap-2 rounded-lg border px-3 text-sm transition-colors duration-150 ${
              filter === f ? 'border-line-strong bg-active text-fg' : 'border-line text-muted hover:bg-raised hover:text-fg'
            }`}
          >
            {t.filters[f]}
            <span className="text-faint tabular-nums">{rows.filter((r) => keep(r, f)).length}</span>
          </button>
        ))}
      </div>
      <div className="mt-4 md:min-h-[436px]">
        <table className="w-full table-fixed text-left text-sm">
          <thead className="hidden text-xs text-faint md:table-header-group">
            <tr className="h-10 border-b border-line">
              {t.columns.map((c, i) => (
                <th key={c} scope="col" className={`pr-4 font-normal ${['w-[28%]', 'w-[14%]', 'w-[14%]', 'w-[28%]', 'w-[16%]'][i]}`}>
                  {c}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.map((r, i) => {
              if (!keep(r, filter)) return null
              const [owner, name] = r.name.split('/')
              return (
                <tr key={r.name} className="grid grid-cols-[1fr_auto] gap-x-4 border-b border-line py-3 md:table-row md:h-14">
                  <td className="truncate pr-4">
                    <span className="text-faint">{owner}/</span>
                    <span className="font-medium">{name}</span>
                  </td>
                  <td className="row-start-2 truncate pr-4 font-mono text-[13px] text-muted">{r.place}</td>
                  <td className="hidden truncate pr-4 font-mono text-[13px] text-muted md:table-cell">{r.branch}</td>
                  <td className="row-span-2 md:row-span-1">
                    <span className="flex flex-col gap-x-5 gap-y-1 md:flex-row md:items-center">
                      {r.ahead ? <Dot color="bg-accent-fg" text={t.ahead(r.ahead)} /> : null}
                      {r.behind ? <Dot color="bg-deleted" text={t.behind(r.behind)} /> : null}
                      {r.dirty ? <Dot color="bg-modified" text={t.dirty(r.dirty)} /> : null}
                      {!r.ahead && !r.behind && !r.dirty ? <Dot color="bg-added" text={t.synced} /> : null}
                    </span>
                  </td>
                  <td className="hidden truncate text-muted md:table-cell">{t.ages[i]}</td>
                </tr>
              )
            })}
          </tbody>
        </table>
      </div>
    </div>
  )
}

const Dot = ({ color, text }: { color: string; text: string }) => (
  <span className="flex items-center gap-2 whitespace-nowrap">
    <span className={`size-1.5 rounded-full ${color}`} aria-hidden />
    {text}
  </span>
)
