import { useCallback, useEffect, useState } from 'react'

import { type Account, get, type Overview, post, type Submission } from '../api'
import { Header } from '../components/Header'
import { day, SubmissionCard } from '../components/SubmissionCard'
import { Area, Button, buttonLook, Field, Problem, Tabs } from '../components/ui'
import type { Lang } from '../copy'
import { type AccountCopy, accountCopies, explain } from '../copy-account'
import { useLang } from '../lang'
import { Enter, Page, useMe, useSend } from './Account'

const title = (lang: Lang) => `${accountCopies[lang].admin} · NEXORA`

export function Admin() {
  const [lang, change] = useLang(title)
  const t = accountCopies[lang]
  const [me, setMe, error] = useMe()
  return (
    <>
      <Header lang={lang} onLang={change} />
      <Page>
        {me?.setup ? (
          <Codes t={t} onDone={() => setMe({ ...me, setup: false })} />
        ) : me?.role === 'admin' ? (
          <Desk t={t} lang={lang} />
        ) : me ? (
          <p className="text-muted">{t.only}</p>
        ) : me === null ? (
          <Enter t={t} onIn={setMe} />
        ) : error ? (
          <Problem>{explain(t, error)}</Problem>
        ) : (
          <p className="text-muted">{t.loading}</p>
        )}
      </Page>
    </>
  )
}

/** The codes of an authenticator application, before anything can be decided. */
function Codes({ t, onDone }: { t: AccountCopy; onDone: () => void }) {
  const [made, setMade] = useState<{ secret: string; link: string }>()
  const [code, setCode] = useState('')
  const { busy, send, problem } = useSend(t)
  return (
    <form
      className="max-w-[440px] space-y-6"
      onSubmit={(e) => {
        e.preventDefault()
        void send(async () => {
          if (!made) return setMade(await post<{ secret: string; link: string }>('codes'))
          await post('codes/confirm', { code: code.replace(/\s/g, '') })
          onDone()
        })
      }}
    >
      <h1 className="display text-3xl leading-[1.15] md:text-[40px]">{t.setup.title}</h1>
      <p className="leading-7 text-muted">{t.setup.body}</p>
      {made && (
        <>
          <div>
            <p className="text-sm font-medium">{t.setup.key}</p>
            <code className="mt-2 block font-mono text-[15px] leading-7 text-accent-fg">{made.secret.match(/.{1,4}/g)!.join(' ')}</code>
            <a href={made.link} className="mt-2 inline-block text-sm text-muted underline underline-offset-4">
              {t.setup.open}
            </a>
          </div>
          <Field label={t.code} required inputMode="numeric" autoComplete="one-time-code" maxLength={7} value={code} onChange={(e) => setCode(e.target.value)} />
        </>
      )}
      <Problem>{problem}</Problem>
      <Button type="submit" look="primary" disabled={busy}>
        {made ? t.setup.confirm : t.setup.start}
      </Button>
    </form>
  )
}

function Desk({ t, lang }: { t: AccountCopy; lang: Lang }) {
  const [tab, setTab] = useState<keyof AccountCopy['adminTabs']>('pending')
  const [all, setAll] = useState<Overview>()
  const [error, setError] = useState<unknown>()
  const load = useCallback(() => {
    get<Overview>('admin').then(setAll).catch(setError)
  }, [])
  useEffect(load, [load])
  const pending = all?.submissions.filter((s) => s.status === 'pending') ?? []
  const decided = all?.submissions.filter((s) => s.status !== 'pending') ?? []
  const offline = decided.filter((s) => s.status === 'approved' && !s.online).length
  const shown = tab === 'pending' ? pending : decided
  return (
    <>
      <div className="flex flex-wrap items-end justify-between gap-4">
        <h1 className="display text-3xl leading-[1.15] md:text-[40px]">{t.admin}</h1>
        <a href="/account/" className={buttonLook('plain')}>
          {t.account}
        </a>
      </div>
      <div className="mt-10">
        <Tabs
          label={t.admin}
          value={tab}
          onPick={setTab}
          tabs={(Object.entries(t.adminTabs) as [typeof tab, string][]).map(([id, name]) => [id, id === 'pending' && pending.length ? `${name} (${pending.length})` : name])}
        />
      </div>
      <div className="mt-8">
        {error ? (
          <Problem>{explain(t, error)}</Problem>
        ) : !all ? (
          <p className="text-muted">{t.loading}</p>
        ) : tab === 'users' ? (
          <Users t={t} lang={lang} users={all.users} onDone={load} />
        ) : tab === 'events' ? (
          <ul className="divide-y divide-line border-y border-line text-sm">
            {all.events.length === 0 && <li className="py-3 text-muted">{t.noEvents}</li>}
            {all.events.map((e, i) => (
              <li key={i} className="flex flex-wrap justify-between gap-x-6 py-3 leading-6">
                <span>
                  {e.actor} <span className="text-muted">{t.actions[e.action] ?? e.action}</span> {e.target}
                </span>
                <span className="text-faint">{new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeStyle: 'short' }).format(e.at)}</span>
              </li>
            ))}
          </ul>
        ) : (
          <>
            {offline > 0 && (
              <div className="mb-6 rounded-xl border border-line-strong p-5 text-sm leading-6">
                <p>{t.publishHint(offline)}</p>
              </div>
            )}
            {shown.length === 0 && <p className="text-muted">{tab === 'pending' ? t.nothing : t.noDecided}</p>}
            <ul className="space-y-4">
              {shown.map((s) => (
                <SubmissionCard key={s.id} s={s} t={t} lang={lang} full>
                  <Decide s={s} t={t} onDone={load} />
                </SubmissionCard>
              ))}
            </ul>
          </>
        )}
      </div>
    </>
  )
}

function Decide({ s, t, onDone }: { s: Submission; t: AccountCopy; onDone: () => void }) {
  const [why, setWhy] = useState<string>()
  const { busy, send, problem } = useSend(t)
  if (s.status !== 'pending' && s.status !== 'approved') return null
  const decide = (decision: string) =>
    void send(async () => {
      await post(`admin/submissions/${s.id}`, { decision, reason: why ?? '' })
      onDone()
    })
  const file = (
    <a href={`/api/submissions/${s.id}/file`} className={buttonLook('plain')}>
      {t.download}
    </a>
  )
  return (
    <div className="mt-5 space-y-4">
      {why !== undefined && <Area label={t.why} value={why} onChange={setWhy} />}
      <Problem>{problem}</Problem>
      <div className="flex flex-wrap gap-3">
        {why !== undefined ? (
          <>
            <Button look="danger" disabled={busy || why.trim() === ''} onClick={() => decide(s.status === 'pending' ? 'refuse' : 'remove')}>
              {t.confirm}
            </Button>
            <Button onClick={() => setWhy(undefined)}>{t.no}</Button>
          </>
        ) : s.status === 'pending' ? (
          <>
            <Button look="primary" disabled={busy} onClick={() => decide('approve')}>
              {t.approve}
            </Button>
            <Button onClick={() => setWhy('')}>{t.refuse}</Button>
            {file}
          </>
        ) : (
          <>
            <Button onClick={() => setWhy('')}>{t.removeExtension}</Button>
            {file}
          </>
        )}
      </div>
    </div>
  )
}

function Users({ t, lang, users, onDone }: { t: AccountCopy; lang: Lang; users: Account[]; onDone: () => void }) {
  const [link, setLink] = useState<{ name: string; url: string }>()
  const { busy, send, problem } = useSend(t)
  const act = (user: Account, action: 'block' | 'unblock' | 'reset') =>
    void send(async () => {
      const { link: url } = await post<{ link?: string }>(`admin/users/${user.id}`, { action })
      if (url) setLink({ name: user.name, url })
      onDone()
    })
  return (
    <>
      <Problem>{problem}</Problem>
      {link && (
        <div className="mb-6 rounded-xl border border-line-strong p-5 text-sm leading-6">
          <p>{t.resetLink(link.name)}</p>
          <code className="mt-2 block font-mono text-[13px] break-all text-accent-fg">{link.url}</code>
        </div>
      )}
      <ul className="divide-y divide-line border-y border-line">
        {users.map((u) => (
          <li key={u.id} className="flex flex-wrap items-center justify-between gap-4 py-4">
            <div className="min-w-0 text-sm leading-6">
              <p className="font-medium">
                {u.name}{' '}
                {u.role === 'admin' ? <span className="font-normal text-faint">{t.adminRole}</span> : u.blocked ? <span className="font-normal text-deleted">{t.blocked}</span> : null}
              </p>
              <p className="break-all text-muted">{u.email}</p>
              <p className="text-faint">
                {day(u.created_at, lang)} · {t.submissions(u.submissions)}
              </p>
            </div>
            {u.role !== 'admin' && (
              <div className="flex gap-2">
                <Button disabled={busy} onClick={() => act(u, 'reset')}>
                  {t.reset}
                </Button>
                <Button look={u.blocked ? 'plain' : 'danger'} disabled={busy} onClick={() => act(u, u.blocked ? 'unblock' : 'block')}>
                  {u.blocked ? t.unblock : t.block}
                </Button>
              </div>
            )}
          </li>
        ))}
      </ul>
    </>
  )
}
