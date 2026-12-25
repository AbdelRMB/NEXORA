import type { ReactNode } from 'react'

import type { Submission } from '../api'
import type { Lang } from '../copy'
import { type AccountCopy, permissionName } from '../copy-account'

const dots = { pending: 'bg-modified', approved: 'bg-added', refused: 'bg-deleted', withdrawn: 'bg-faint', removed: 'bg-faint' }

export const day = (at: number, lang: Lang) => new Intl.DateTimeFormat(lang, { dateStyle: 'medium' }).format(at)
export const fileSize = (n: number, lang: Lang) =>
  new Intl.NumberFormat(lang, { style: 'unit', unit: n < 1e6 ? 'kilobyte' : 'megabyte', maximumFractionDigits: 1 }).format(n / (n < 1e6 ? 1e3 : 1e6))

export function Row({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="grid grid-cols-[112px_1fr] gap-4 py-1 text-sm leading-6">
      <dt className="text-faint">{name}</dt>
      <dd className="min-w-0 break-words">{children}</dd>
    </div>
  )
}

/** What an extension is and asks for. Its texts come from strangers: only shown as text. */
export function SubmissionCard({ s, t, lang, full = false, children }: { s: Submission; t: AccountCopy; lang: Lang; full?: boolean; children?: ReactNode }) {
  const d = t.details
  const status = s.status === 'approved' ? (s.online ? t.online : t.soon) : t.status[s.status]
  return (
    <li className="rounded-xl border border-line bg-subtle p-5 md:p-6">
      <div className="flex flex-wrap items-baseline justify-between gap-x-6 gap-y-2">
        <h3 className="text-lg font-medium break-words">
          {lang === 'fr' ? s.name_fr : s.name_en} <span className="font-mono text-sm font-normal text-faint">{s.version}</span>
        </h3>
        <p className="flex items-center gap-2 text-sm text-muted">
          <span className={`size-1.5 rounded-full ${dots[s.status]}`} aria-hidden />
          {status}
        </p>
      </div>
      <p className="mt-1 leading-7 text-muted">{lang === 'fr' ? s.description_fr : s.description_en}</p>
      <dl className="mt-4">
        <Row name={d.permissions}>{s.permissions.length ? s.permissions.map((p) => <span key={p} className="block">{permissionName(t, p)}</span>) : t.noPermission}</Row>
        <Row name={d.id}>
          <span className="font-mono text-[13px]">{s.extension}</span>
        </Row>
        {full && (
          <>
            <Row name={d.by}>{s.user ?? t.deleted}</Row>
            <Row name={d.author}>{s.author}</Row>
            <Row name={d.license}>{s.license}</Row>
            <Row name={d.key}>
              <span className="font-mono text-[13px]">{s.fingerprint}</span>
            </Row>
            <Row name={d.size}>{fileSize(s.size, lang)}</Row>
            {s.source && (
              <Row name={d.source}>
                <a href={s.source} target="_blank" rel="noopener noreferrer nofollow" className="text-accent-fg underline underline-offset-4">
                  {s.source}
                </a>
              </Row>
            )}
            {s.note && (
              <Row name={d.note}>
                <span className="whitespace-pre-wrap">{s.note}</span>
              </Row>
            )}
          </>
        )}
        <Row name={d.date}>{day(s.created_at, lang)}</Row>
        {s.reason && (
          <Row name={t.reason}>
            <span className="whitespace-pre-wrap">{s.reason}</span>
          </Row>
        )}
      </dl>
      {children}
    </li>
  )
}
