import { type ReactNode, useState } from 'react'

import { Invalid, newKey, pack, readManifest } from '../../server/dwx'
import { Header } from '../components/Header'
import { Button, buttonLook, Problem } from '../components/ui'
import type { Lang } from '../copy'
import { accountCopies, explain } from '../copy-account'
import { developerCopies } from '../copy-developers'
import code from '../example/lib.rs?raw'
import manifest from '../example/manifest.json?raw'
import { useLang } from '../lang'

const title = (lang: Lang) => `${developerCopies[lang].title} · NEXORA`

const blocks = [
  ['heading', 'text'],
  ['text', 'text, muted'],
  ['code', 'text'],
  ['list', 'items'],
  ['table', 'columns, rows'],
  ['input', 'id, label, value'],
  ['button', 'id, label'],
]

export function Developers() {
  const [lang, change] = useLang(title)
  const t = developerCopies[lang]
  return (
    <>
      <Header lang={lang} onLang={change} />
      <main className="mx-auto max-w-[880px] px-4 pt-12 pb-24 md:px-6 md:pt-16">
        <h1 className="display text-3xl leading-[1.15] md:text-[40px]">{t.title}</h1>
        <p className="mt-4 max-w-[62ch] text-lg leading-8 text-muted">{t.body}</p>

        <Part title={t.manifest.title} body={t.manifest.body}>
          <Source name="manifest.json" text={manifest} />
        </Part>
        <Part title={t.code.title} body={t.code.body}>
          <Source name="src/lib.rs" text={code} />
          <Source name={t.code.build} text="cargo build --release --target wasm32-unknown-unknown" />
        </Part>
        <Part title={t.events} body={t.code.events}>
          <Table head={t.tables.events} rows={t.tables.eventRows} />
        </Part>
        <Part title={t.calls} body={t.callsBody}>
          <Table head={t.tables.calls} rows={t.tables.callRows} code={2} />
        </Part>
        <Part title={t.blocks} body={t.blocksBody}>
          <Table head={t.tables.blocks} rows={blocks} code={2} />
          <p className="mt-6 max-w-[62ch] leading-7 text-muted">{t.limits}</p>
        </Part>
        <Part title={t.sign.title} body={t.sign.body}>
          <Sign lang={lang} />
        </Part>
        <Part title={t.submit.title} body={t.submit.body}>
          <a href="/account/" className={`${buttonLook('primary')} mt-6`}>
            {t.submit.button}
          </a>
        </Part>
      </main>
    </>
  )
}

const Part = ({ title, body, children }: { title: string; body: string; children: ReactNode }) => (
  <section className="mt-16">
    <h2 className="display text-2xl leading-8">{title}</h2>
    <p className="mt-3 max-w-[62ch] leading-7 text-muted">{body}</p>
    {children}
  </section>
)

const Source = ({ name, text }: { name: string; text: string }) => (
  <figure className="mt-6 overflow-hidden rounded-xl border border-line bg-subtle">
    <figcaption className="border-b border-line px-5 py-3 font-mono text-xs text-muted">{name}</figcaption>
    <pre className="overflow-x-auto p-5 font-mono text-[13px] leading-6" tabIndex={0}>
      {text.trimEnd()}
    </pre>
  </figure>
)

const Table = ({ head, rows, code: codes = 1 }: { head: string[]; rows: string[][]; code?: number }) => (
  <div className="mt-6 overflow-x-auto">
    <table className="w-full min-w-[560px] text-left text-sm leading-6">
      <thead className="text-faint">
        <tr className="border-b border-line">
          {head.map((h) => (
            <th key={h} scope="col" className="py-2 pr-6 font-normal">
              {h}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {rows.map((row) => (
          <tr key={row[0]} className="border-b border-line align-top">
            {row.map((cell, i) => (
              <td key={i} className={`py-3 pr-6 ${i < codes ? 'font-mono text-[13px]' : 'text-muted'}`}>
                {cell}
              </td>
            ))}
          </tr>
        ))}
      </tbody>
    </table>
  </div>
)

function save(name: string, content: BlobPart) {
  const url = URL.createObjectURL(new Blob([content], { type: 'application/octet-stream' }))
  const link = document.createElement('a')
  link.href = url
  link.download = name
  link.click()
  setTimeout(() => URL.revokeObjectURL(url), 10_000)
}

/** Signs in the browser: the files and the key stay on the computer. */
function Sign({ lang }: { lang: Lang }) {
  const t = developerCopies[lang].sign
  const [files, setFiles] = useState<{ manifest?: File; code?: File; key?: File }>({})
  const [made, setMade] = useState<string>()
  const [problem, setProblem] = useState<string>()
  const make = async () => {
    setMade(undefined)
    setProblem(undefined)
    try {
      const text = await files.manifest!.text()
      const { id, version } = readManifest(text)
      const file = await pack(text, new Uint8Array(await files.code!.arrayBuffer()), await files.key!.text())
      const name = `${id}-${version}.dwx`
      save(name, file)
      setMade(name)
    } catch (e) {
      setProblem(e instanceof Invalid ? explain(accountCopies[lang], e) : t.unsupported)
    }
  }
  const create = () => {
    const name = 'nexora-author.key'
    const key = newKey()
    save(name, key)
    setFiles({ ...files, key: new File([key], name) })
  }
  const picks = [
    ['manifest', t.manifest, '.json'],
    ['code', t.code, '.wasm'],
    ['key', t.key, '.key,.txt'],
  ] as const
  return (
    <div className="mt-6 rounded-xl border border-line bg-subtle p-5 md:p-6">
      <div className="divide-y divide-line">
        {picks.map(([id, name, accept]) => (
          <div key={id} className="flex flex-wrap items-center gap-3 py-3 first:pt-0">
            <span className="w-36 text-sm">{name}</span>
            <span className="min-w-0 flex-1 truncate font-mono text-[13px] text-muted">{files[id]?.name}</span>
            {id === 'key' && !files.key && <Button onClick={create}>{t.newKey}</Button>}
            <label className={`${buttonLook('plain')} cursor-pointer focus-within:outline-2 focus-within:outline-offset-2 focus-within:outline-accent-fg`}>
              {t.choose}
              <input type="file" accept={accept} aria-label={`${t.choose} : ${name}`} className="sr-only" onChange={(e) => e.target.files?.[0] && setFiles({ ...files, [id]: e.target.files[0] })} />
            </label>
          </div>
        ))}
      </div>
      <div className="mt-4 space-y-4">
        <Problem>{problem}</Problem>
        {made && <p className="text-sm leading-6 text-added">{t.done(made)}</p>}
        <Button look="primary" disabled={!files.manifest || !files.code || !files.key} onClick={() => void make()}>
          {t.make}
        </Button>
      </div>
    </div>
  )
}
