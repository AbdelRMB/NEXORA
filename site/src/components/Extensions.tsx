import { useEffect, useState } from 'react'

import { get } from '../api'
import type { Copy, Lang } from '../copy'
import { accountCopies, permissionName } from '../copy-account'
import { Rating, type Rated } from './Rating'
import { buttonLook } from './ui'

const manifest = `{
  "id": "com.example.hello",
  "name": "Hello",
  "version": "1.0.0",
  "engine": "^1.1",
  "description": "Says hello.",
  "author": "Example",
  "license": "MIT",
  "permissions": ["projects:read"],
  "contributes": {
    "commands": ["com.example.hello.say"]
  },
  "titles": {
    "com.example.hello.say": {
      "en": "Say hello",
      "fr": "Dire bonjour"
    }
  }
}`

interface Listed extends Rated {
  name: Record<Lang, string>
  description: Record<Lang, string>
  author: string
  permissions: string[]
}

export function Extensions({ t, lang }: { t: Copy['extensions']; lang: Lang }) {
  const [listed, setListed] = useState<Listed[]>([])
  useEffect(() => {
    // Without an answer, the ones of NEXORA are shown.
    get<{ extensions: Listed[] }>('extensions')
      .then((a) => setListed(a.extensions))
      .catch(() => undefined)
  }, [])
  const items = listed.length
    ? listed.map((e) => ({
        name: e.name[lang] || e.name.en,
        text: e.description[lang] || e.description.en,
        author: e.author,
        asks: e.permissions.map((p) => permissionName(accountCopies[lang], p)),
        rated: e,
      }))
    : t.items.map((i) => ({ ...i, author: 'NEXORA', rated: undefined }))
  return (
    <>
      <h3 className="mt-10 text-sm text-faint">{t.catalogue}</h3>
      <ul className="mt-3 divide-y divide-line border-y border-line">
        {items.map((item) => (
          <li key={item.name} className="grid gap-x-12 gap-y-3 py-5 md:grid-cols-[1fr_320px]">
            <div>
              <p className="text-lg font-medium">
                {item.name} <span className="text-sm font-normal text-faint">{item.author}</span>
              </p>
              <p className="mt-1 max-w-[56ch] leading-7 text-muted">{item.text}</p>
              {item.rated && <Rating t={t.rating} lang={lang} name={item.name} rated={item.rated} />}
            </div>
            <div className="text-sm leading-6">
              <p className="text-faint">{item.asks.length > 0 ? t.asks : t.asksNothing}</p>
              {item.asks.map((ask) => (
                <p key={ask}>{ask}</p>
              ))}
            </div>
          </li>
        ))}
      </ul>
      {listed.length > 0 && !listed.some((e) => e.canRate) && (
        <p className="mt-4 text-sm text-muted">
          <a href="/account/" className="underline underline-offset-4 hover:text-fg">
            {t.rating.signIn}
          </a>
        </p>
      )}
      <p className="mt-6 leading-7 text-muted">
        {t.modules} <span className="text-fg">{t.moduleNames.join(', ')}</span>
      </p>

      <div id="create" className="mt-20 grid gap-12 lg:grid-cols-[1fr_440px] lg:gap-16">
        <div>
          <h3 className="display text-2xl leading-8">{t.make.title}</h3>
          <ol className="mt-6 space-y-6">
            {t.make.steps.map(([name, text], i) => (
              <li key={name} className="grid grid-cols-[24px_1fr] gap-3">
                <span className="font-mono text-sm leading-7 text-faint tabular-nums">{i + 1}</span>
                <div className="leading-7">
                  <p className="font-medium">{name}</p>
                  <p className="max-w-[56ch] text-muted">{text}</p>
                </div>
              </li>
            ))}
          </ol>
        </div>
        <figure className="self-start overflow-hidden rounded-xl border border-line-strong/70 bg-subtle">
          <figcaption className="border-b border-line px-5 py-3 font-mono text-xs text-muted">{t.make.file}</figcaption>
          <pre className="overflow-x-auto p-5 font-mono text-[13px] leading-6" tabIndex={0}>
            {manifest.split(/("[^"]*"(?=:))/).map((part, i) => (i % 2 ? <span key={i} className="text-accent-fg">{part}</span> : part))}
          </pre>
        </figure>
      </div>
      <div className="mt-10 flex flex-wrap gap-3">
        <a href="/account/" className={buttonLook('primary')}>
          {t.make.submit}
        </a>
        <a href="/developers/" className={buttonLook('plain')}>
          {t.make.guide}
        </a>
      </div>
      <p className="mt-6 max-w-[72ch] text-sm leading-6 text-muted">{t.make.state}</p>
    </>
  )
}
