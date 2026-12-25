import { type FormEvent, type ReactNode, useCallback, useEffect, useState } from 'react'

import { open, type Package } from '../../server/dwx'
import { ApiError, get, type Me, post, type Submission, submit } from '../api'
import { Header } from '../components/Header'
import { SubmissionCard } from '../components/SubmissionCard'
import { Area, Button, buttonLook, Field, Problem, Tabs } from '../components/ui'
import type { Lang } from '../copy'
import { type AccountCopy, accountCopies, explain, permissionName } from '../copy-account'
import { useLang } from '../lang'

const title = (lang: Lang) => `${accountCopies[lang].account} · NEXORA`

/** The user, `null` signed out, `undefined` not known yet. */
export function useMe(): [Me | null | undefined, (me: Me | null) => void, unknown] {
  const [me, setMe] = useState<Me | null>()
  const [error, setError] = useState<unknown>()
  useEffect(() => {
    get<{ user: Me | null }>('me')
      .then((a) => setMe(a.user))
      .catch(setError)
  }, [])
  return [me, setMe, error]
}

export const Page = ({ children }: { children: ReactNode }) => (
  <main className="mx-auto min-h-[calc(100vh-65px)] max-w-[880px] px-4 pt-12 pb-24 md:px-6 md:pt-16">{children}</main>
)

/** A form that sends once at a time and says what went wrong. */
export function useSend(t: AccountCopy) {
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState<unknown>()
  const send = async (work: () => Promise<void>) => {
    setBusy(true)
    setProblem(undefined)
    try {
      await work()
    } catch (e) {
      setProblem(e)
    }
    setBusy(false)
  }
  return { busy, send, problem: problem === undefined ? undefined : explain(t, problem) }
}

export function Account() {
  const [lang, change] = useLang(title)
  const t = accountCopies[lang]
  const [me, setMe, error] = useMe()
  // The link of an administrator, taken out of the address at once.
  const [reset, setReset] = useState(() => /^#reset=([\w-]+)$/.exec(location.hash)?.[1])
  useEffect(() => {
    if (reset) history.replaceState(null, '', location.pathname)
  }, [reset])
  return (
    <>
      <Header lang={lang} onLang={change} />
      <Page>
        {reset ? (
          <Reset t={t} token={reset} onDone={() => setReset(undefined)} />
        ) : me ? (
          <Space t={t} lang={lang} me={me} onOut={() => setMe(null)} />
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

const H1 = ({ children }: { children: ReactNode }) => <h1 className="display text-3xl leading-[1.15] md:text-[40px]">{children}</h1>

export function Enter({ t, onIn }: { t: AccountCopy; onIn: (me: Me) => void }) {
  const [mode, setMode] = useState<'in' | 'up'>('in')
  const [form, setForm] = useState({ login: '', name: '', email: '', password: '', code: '' })
  const [asksCode, setAsksCode] = useState(false)
  const { busy, send, problem } = useSend(t)
  const set = (key: keyof typeof form) => ({ value: form[key], onChange: (e: { target: { value: string } }) => setForm({ ...form, [key]: e.target.value }) })
  const go = (e: FormEvent) => {
    e.preventDefault()
    const { login, name, email, password, code } = form
    void send(async () => {
      try {
        const { user } =
          mode === 'in'
            ? await post<{ user: Me }>('login', { login, password, code: code.replace(/\s/g, '') })
            : await post<{ user: Me }>('register', { name, email, password })
        onIn(user)
      } catch (e) {
        if (!(e instanceof ApiError) || e.code !== 'code') throw e
        setAsksCode(true)
      }
    })
  }
  return (
    <div className="max-w-[440px]">
      <H1>{mode === 'in' ? t.signIn : t.signUp}</H1>
      <p className="mt-4 leading-7 text-muted">{t.intro}</p>
      <form className="mt-8 space-y-5" onSubmit={go} key={mode}>
        {mode === 'in' ? (
          <Field label={t.login} required autoComplete="username" autoCapitalize="none" {...set('login')} />
        ) : (
          <>
            <Field label={t.name} hint={t.nameHint} required autoComplete="username" autoCapitalize="none" pattern="[A-Za-z0-9][A-Za-z0-9_\-]{2,29}" maxLength={30} {...set('name')} />
            <Field label={t.email} hint={t.emailHint} required type="email" autoComplete="email" {...set('email')} />
          </>
        )}
        <Field
          label={t.password}
          hint={mode === 'up' ? t.passwordHint : undefined}
          required
          type="password"
          minLength={mode === 'up' ? 10 : undefined}
          maxLength={200}
          autoComplete={mode === 'in' ? 'current-password' : 'new-password'}
          {...set('password')}
        />
        {mode === 'in' && asksCode && <Field label={t.code} hint={t.codeHint} required autoFocus inputMode="numeric" autoComplete="one-time-code" maxLength={7} {...set('code')} />}
        <Problem>{problem}</Problem>
        <div className="flex flex-wrap items-center gap-3">
          <Button type="submit" look="primary" disabled={busy}>
            {mode === 'in' ? t.signIn : t.signUp}
          </Button>
          <button type="button" onClick={() => setMode(mode === 'in' ? 'up' : 'in')} className="h-10 rounded-lg px-3 text-sm text-muted hover:bg-raised hover:text-fg">
            {mode === 'in' ? t.signUp : t.signIn}
          </button>
        </div>
      </form>
      {mode === 'in' && <p className="mt-8 text-sm leading-6 text-faint">{t.forgot}</p>}
    </div>
  )
}

function Reset({ t, token, onDone }: { t: AccountCopy; token: string; onDone: () => void }) {
  const [password, setPassword] = useState('')
  const [done, setDone] = useState(false)
  const { busy, send, problem } = useSend(t)
  if (done) {
    return (
      <div className="space-y-6">
        <p>{t.resetDone}</p>
        <Button onClick={onDone}>{t.signIn}</Button>
      </div>
    )
  }
  return (
    <form
      className="max-w-[440px] space-y-6"
      onSubmit={(e) => {
        e.preventDefault()
        void send(async () => {
          await post('reset', { token, password })
          setDone(true)
        })
      }}
    >
      <H1>{t.resetTitle}</H1>
      <Field label={t.next} hint={t.passwordHint} type="password" required minLength={10} maxLength={200} autoComplete="new-password" value={password} onChange={(e) => setPassword(e.target.value)} />
      <Problem>{problem}</Problem>
      <Button type="submit" look="primary" disabled={busy}>
        {t.save}
      </Button>
    </form>
  )
}

function Space({ t, lang, me, onOut }: { t: AccountCopy; lang: Lang; me: Me; onOut: () => void }) {
  const [tab, setTab] = useState<keyof AccountCopy['tabs']>('extensions')
  const [list, setList] = useState<Submission[]>()
  const [error, setError] = useState<unknown>()
  const load = useCallback(() => {
    get<{ submissions: Submission[] }>('submissions')
      .then((a) => setList(a.submissions))
      .catch(setError)
  }, [])
  useEffect(load, [load])
  return (
    <>
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <H1>{me.name}</H1>
          <p className="mt-2 text-muted">{me.email}</p>
        </div>
        <div className="flex gap-2">
          {me.role === 'admin' && (
            <a href="/admin/" className={buttonLook('plain')}>
              {t.admin}
            </a>
          )}
          <Button onClick={() => void post('logout').finally(onOut)}>{t.signOut}</Button>
        </div>
      </div>
      <div className="mt-10">
        <Tabs label={t.account} value={tab} onPick={setTab} tabs={Object.entries(t.tabs) as [typeof tab, string][]} />
      </div>
      <div className="mt-8">
        {tab === 'extensions' &&
          (error ? (
            <Problem>{explain(t, error)}</Problem>
          ) : !list ? (
            <p className="text-muted">{t.loading}</p>
          ) : list.length === 0 ? (
            <div className="space-y-6">
              <p className="text-muted">{t.none}</p>
              <Button look="primary" onClick={() => setTab('propose')}>
                {t.propose.title}
              </Button>
            </div>
          ) : (
            <ul className="space-y-4">
              {list.map((s) => (
                <SubmissionCard key={s.id} s={s} t={t} lang={lang}>
                  {(s.status === 'pending' || s.status === 'approved') && <Withdraw s={s} t={t} onDone={load} />}
                </SubmissionCard>
              ))}
            </ul>
          ))}
        {tab === 'propose' && (
          <Propose
            t={t}
            onSent={() => {
              load()
              setTab('extensions')
            }}
          />
        )}
        {tab === 'settings' && <Settings t={t} me={me} onOut={onOut} />}
      </div>
    </>
  )
}

function Withdraw({ s, t, onDone }: { s: Submission; t: AccountCopy; onDone: () => void }) {
  const [asked, setAsked] = useState(false)
  const { busy, send, problem } = useSend(t)
  return (
    <div className="mt-4 flex flex-wrap items-center gap-3">
      {asked ? (
        <>
          <p className="text-sm">{t.withdrawAsk[s.status as 'pending' | 'approved']}</p>
          <Button look="danger" disabled={busy} onClick={() => void send(async () => (await post(`submissions/${s.id}/withdraw`), onDone()))}>
            {t.yes}
          </Button>
          <Button onClick={() => setAsked(false)}>{t.no}</Button>
        </>
      ) : (
        <Button onClick={() => setAsked(true)}>{t.withdraw}</Button>
      )}
      <Problem>{problem}</Problem>
    </div>
  )
}

function Propose({ t, onSent }: { t: AccountCopy; onSent: () => void }) {
  const p = t.propose
  const [file, setFile] = useState<{ bytes: Uint8Array<ArrayBuffer>; read: Package }>()
  const [form, setForm] = useState({ french: '', source: '', note: '' })
  const { busy, send, problem } = useSend(t)
  const choose = (picked?: File) => {
    if (!picked) return
    setFile(undefined)
    void send(async () => {
      const bytes = new Uint8Array(await picked.arrayBuffer())
      setFile({ bytes, read: await open(bytes) })
    })
  }
  return (
    <form
      className="max-w-[600px] space-y-6"
      onSubmit={(e) => {
        e.preventDefault()
        if (file) {
          void send(async () => {
            await submit(file.bytes, form)
            onSent()
          })
        }
      }}
    >
      <div>
        <h2 className="text-xl font-medium">{p.title}</h2>
        <p className="mt-2 leading-7 text-muted">{p.body}</p>
        <a href="/developers/" className="mt-2 inline-block text-sm text-accent-fg underline underline-offset-4">
          {p.guide}
        </a>
      </div>
      <div className="rounded-xl border border-line bg-subtle p-5">
        {file && (
          <div className="mb-4">
            <p className="font-medium">
              {file.read.manifest.name} <span className="font-mono text-sm font-normal text-faint">{file.read.manifest.version}</span>
            </p>
            <p className="font-mono text-[13px] text-muted">{file.read.manifest.id}</p>
            <p className="mt-2 text-sm text-muted">
              {file.read.manifest.permissions.map((x) => permissionName(t, x)).join(', ') || t.noPermission}
            </p>
          </div>
        )}
        <label className={`${buttonLook('plain')} cursor-pointer focus-within:outline-2 focus-within:outline-offset-2 focus-within:outline-accent-fg`}>
          {file ? p.other : p.choose}
          <input type="file" accept=".dwx" className="sr-only" onChange={(e) => choose(e.target.files?.[0])} />
        </label>
        <p className="mt-3 text-sm text-faint">{p.file}</p>
      </div>
      <Field label={p.french} lang="fr" maxLength={200} placeholder={file?.read.manifest.description} value={form.french} onChange={(e) => setForm({ ...form, french: e.target.value })} />
      <Field label={p.source} hint={p.sourceHint} type="url" pattern="https://.*" maxLength={300} value={form.source} onChange={(e) => setForm({ ...form, source: e.target.value })} />
      <Area label={p.note} value={form.note} onChange={(note) => setForm({ ...form, note })} />
      <Problem>{problem}</Problem>
      <Button type="submit" look="primary" disabled={busy || !file}>
        {p.send}
      </Button>
    </form>
  )
}

function Settings({ t, me, onOut }: { t: AccountCopy; me: Me; onOut: () => void }) {
  const [form, setForm] = useState({ current: '', next: '' })
  const [changed, setChanged] = useState(false)
  const [password, setPassword] = useState('')
  const change = useSend(t)
  const remove = useSend(t)
  return (
    <div className="max-w-[440px] space-y-16">
      <form
        className="space-y-5"
        onSubmit={(e) => {
          e.preventDefault()
          setChanged(false)
          void change.send(async () => {
            await post('password', form)
            setForm({ current: '', next: '' })
            setChanged(true)
          })
        }}
      >
        <h2 className="text-xl font-medium">{t.changePassword}</h2>
        <Field label={t.current} type="password" required autoComplete="current-password" value={form.current} onChange={(e) => setForm({ ...form, current: e.target.value })} />
        <Field label={t.next} hint={t.passwordHint} type="password" required minLength={10} maxLength={200} autoComplete="new-password" value={form.next} onChange={(e) => setForm({ ...form, next: e.target.value })} />
        <Problem>{change.problem}</Problem>
        {changed && <p className="text-sm text-added">{t.changed}</p>}
        <Button type="submit" disabled={change.busy}>
          {t.save}
        </Button>
      </form>
      {me.role !== 'admin' && (
        <form
          className="space-y-5"
          onSubmit={(e) => {
            e.preventDefault()
            void remove.send(async () => {
              await post('delete-account', { password })
              onOut()
            })
          }}
        >
          <h2 className="text-xl font-medium">{t.remove}</h2>
          <p className="leading-7 text-muted">{t.removeBody}</p>
          <Field label={t.current} type="password" required autoComplete="current-password" value={password} onChange={(e) => setPassword(e.target.value)} />
          <Problem>{remove.problem}</Problem>
          <Button type="submit" look="danger" disabled={remove.busy}>
            {t.removeButton}
          </Button>
        </form>
      )}
    </div>
  )
}
