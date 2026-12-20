import { Download, Languages } from 'lucide-react'
import { useEffect, useState } from 'react'

import { AppDemo } from './components/AppDemo'
import { Graph } from './components/Graph'
import { Notes } from './components/Notes'
import { PullRequest } from './components/PullRequest'
import { Rail, Section } from './components/Rail'
import { Repositories } from './components/Repositories'
import { Terminals } from './components/Terminals'
import { copies, type Lang } from './copy'
import { installer, useRelease } from './release'

const KEY = 'nexora-lang'

function firstLang(): Lang {
  try {
    const saved = localStorage.getItem(KEY)
    if (saved === 'fr' || saved === 'en') return saved
  } catch {
    // Storage can be blocked: the language of the browser decides.
  }
  return navigator.language.toLowerCase().startsWith('fr') ? 'fr' : 'en'
}

const primary =
  'inline-flex items-center justify-center gap-2 rounded-lg bg-accent font-medium text-white transition-colors duration-150 hover:bg-accent-hover'

export function App() {
  const [lang, setLang] = useState(firstLang)
  const t = copies[lang]
  const release = useRelease()
  useEffect(() => {
    document.documentElement.lang = lang
    document.title = t.title
  }, [lang, t])
  const switchLang = () => {
    const next = lang === 'fr' ? 'en' : 'fr'
    setLang(next)
    try {
      localStorage.setItem(KEY, next)
    } catch {
      // The choice then lasts as long as the page.
    }
  }
  const links = ['repositories', 'github', 'terminals', 'news'] as const

  return (
    <>
      <header className="sticky top-0 z-20 border-b border-line bg-page">
        <nav aria-label={t.nav.label} className="mx-auto flex h-16 max-w-[1248px] items-center gap-8 px-6">
          <a href="#top" className="flex items-center gap-2.5 text-[17px] font-semibold">
            <img src="/icon.svg" alt="" width={28} height={28} />
            NEXORA
          </a>
          <div className="hidden gap-6 text-sm text-muted md:flex">
            {links.map((id) => (
              <a key={id} href={`#${id}`} className="transition-colors duration-150 hover:text-fg">
                {t.nav[id]}
              </a>
            ))}
          </div>
          <div className="ml-auto flex items-center gap-2">
            <button
              type="button"
              onClick={switchLang}
              title={t.nav.language}
              aria-label={t.nav.language}
              className="flex h-9 items-center gap-2 rounded-lg px-3 text-sm text-muted transition-colors duration-150 hover:bg-raised hover:text-fg"
            >
              <Languages size={16} strokeWidth={1.5} />
              {lang === 'fr' ? 'EN' : 'FR'}
            </button>
            <a
              href="#download"
              className="flex h-9 items-center rounded-lg bg-fg px-4 text-sm font-medium text-page transition-colors duration-150 hover:bg-white"
            >
              {t.nav.download}
            </a>
          </div>
        </nav>
      </header>

      <main id="top" className="mx-auto max-w-[1248px] px-6">
        <div className="relative lg:flex lg:h-[496px] lg:items-center">
          <div className="rise pt-16 pb-12 lg:w-[720px] lg:py-0">
            <h1 className="text-[40px] leading-[1.05] font-medium tracking-[-0.03em] text-balance md:text-[64px]">{t.hero.title}</h1>
            <p className="mt-6 max-w-[34rem] text-lg leading-7 text-muted">{t.hero.body}</p>
            <div className="mt-8 flex flex-wrap gap-3">
              <a href={installer(release.version, 'user')} className={`${primary} h-12 px-5`}>
                <Download size={18} strokeWidth={1.5} />
                {t.hero.download}
              </a>
              <a
                href="#repositories"
                className="inline-flex h-12 items-center rounded-lg border border-line-strong bg-raised px-5 font-medium transition-colors duration-150 hover:bg-active"
              >
                {t.hero.details}
              </a>
            </div>
            <p className="mt-4 text-sm text-faint">{t.hero.meta(release.version)}</p>
          </div>
          <div className="absolute top-0 right-0 hidden h-[496px] w-[440px] lg:block">
            <Graph label={t.hero.graph} />
          </div>
        </div>
        <div className="rise" style={{ animationDelay: '120ms' }}>
          <AppDemo t={t.demo} />
        </div>
        <p className="mt-4 text-center text-sm text-muted">{t.hero.demo}</p>

        <Rail>
          <Section id="repositories" title={t.repositories.title} body={t.repositories.body}>
            <Repositories t={t.repositories} />
          </Section>

          <section id="github" aria-labelledby="github-title" className="relative grid gap-12 pt-24 lg:grid-cols-[5fr_6fr] lg:items-center lg:gap-16 lg:pt-32">
            <div className="relative">
              <span aria-hidden className="absolute top-3.5 -left-16 hidden size-4 rounded-full border-2 border-fg bg-page lg:block" />
              <h2 id="github-title" className="text-3xl leading-[1.15] font-medium tracking-[-0.02em] text-balance md:text-[40px]">
                {t.github.title}
              </h2>
              <p className="mt-4 text-base leading-7 text-muted md:text-lg">{t.github.body}</p>
              <ul className="mt-8 divide-y divide-line border-y border-line">
                {t.github.points.map((p) => (
                  <li key={p} className="py-3 leading-6">
                    {p}
                  </li>
                ))}
              </ul>
            </div>
            <PullRequest t={t.github.pr} />
          </section>

          <Section id="terminals" title={t.terminals.title} body={t.terminals.body}>
            <div className="mt-10">
              <Terminals />
            </div>
          </Section>

          <Section id="trust" title={t.trust.title}>
            <dl className="mt-10 grid gap-x-16 gap-y-10 md:grid-cols-2">
              {t.trust.items.map(([name, text]) => (
                <div key={name}>
                  <dt className="text-lg font-medium">{name}</dt>
                  <dd className="mt-2 max-w-[52ch] leading-7 text-muted">{text}</dd>
                </div>
              ))}
            </dl>
            <p className="mt-10 max-w-[80ch] text-sm leading-6 text-faint">{t.trust.note}</p>
          </Section>

          <Section id="news" title={t.news.title(release.version)} body={t.news.body}>
            <div className="mt-10 max-w-[880px]">
              {release.notes?.[lang] ? (
                <Notes text={release.notes[lang]} />
              ) : (
                <p className="text-muted">{release.state === 'loading' ? t.news.loading : t.news.missing}</p>
              )}
            </div>
          </Section>

          <Section id="download" title={t.download.title} body={t.download.body}>
            <div className="mt-10 grid gap-12 lg:grid-cols-[5fr_6fr] lg:gap-16">
              <div>
                <a href={installer(release.version, 'user')} className={`${primary} h-12 px-5`}>
                  <Download size={18} strokeWidth={1.5} />
                  {t.download.user}
                </a>
                <p className="mt-4 text-sm">
                  <a href={installer(release.version, 'machine')} className="text-muted underline decoration-line-strong underline-offset-4 hover:text-fg">
                    {t.download.machine}
                  </a>
                </p>
                <p className="mt-8 max-w-[46ch] text-sm leading-6 text-muted">{t.download.warning}</p>
              </div>
              <dl className="divide-y divide-line border-y border-line text-sm">
                {t.download.requirements.map(([name, text]) => (
                  <div key={name} className="grid grid-cols-[96px_1fr] gap-4 py-4 leading-6">
                    <dt className="text-faint">{name}</dt>
                    <dd>{text}</dd>
                  </div>
                ))}
              </dl>
            </div>
            <p className="mt-12 text-sm text-faint">{t.download.next}</p>
          </Section>
        </Rail>
      </main>

      <footer className="mt-24 border-t border-line">
        <div className="mx-auto flex max-w-[1248px] flex-wrap items-center justify-between gap-4 px-6 py-8 text-sm text-faint">
          <span>© 2026 NEXORA</span>
          <span>{t.footer}</span>
        </div>
      </footer>
    </>
  )
}
