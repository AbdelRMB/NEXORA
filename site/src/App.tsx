import { Download } from 'lucide-react'
import { useState } from 'react'

import { Cables } from './components/Cables'
import { Demo } from './components/Demo'
import { Extensions } from './components/Extensions'
import { Header } from './components/Header'
import { Notes } from './components/Notes'
import { PullRequest } from './components/PullRequest'
import { Section } from './components/Rail'
import { Repositories } from './components/Repositories'
import { Terminals } from './components/Terminals'
import { Tour } from './components/Tour'
import { copies, type Lang } from './copy'
import { useLang } from './lang'
import { installer, isBeta, useRelease } from './release'

const title = (lang: Lang) => copies[lang].title

const primary =
  'inline-flex items-center justify-center gap-2 rounded-lg bg-accent font-medium text-white transition-colors duration-150 hover:bg-accent-hover'

export function App() {
  const [lang, change] = useLang(title)
  const t = copies[lang]
  const release = useRelease()
  const [push, setPush] = useState({ drive: 0, count: 0 })

  return (
    <>
      <Header lang={lang} onLang={change} home />

      <main id="top" className="overflow-x-clip">
        <div className="mx-auto max-w-[1248px] px-6">
          <div className="relative lg:flex lg:h-[600px] lg:items-center">
            <div className="rise relative z-10 pt-16 lg:w-[700px] lg:pt-0 lg:pb-8">
              <h1 className="display text-[36px] leading-[1.08] text-balance md:text-[60px]">{t.hero.title}</h1>
              <p className="mt-6 max-w-[34rem] text-lg leading-8 text-muted">{t.hero.body}</p>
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
              <p className="mt-4 text-sm text-faint">{t.hero.meta(release.version, isBeta(release.version))}</p>
            </div>
            <Cables label={t.hero.graph} viewBox="0 0 1600 604" className="absolute top-0 left-1/2 hidden h-[604px] w-[1600px] max-w-none lg:block" push={push} />
            <Cables label={t.hero.graph} viewBox="140 330 490 274" className="mt-8 -mb-1 ml-auto w-full max-w-[490px] lg:hidden" push={push} />
          </div>
          <div className="relative">
            <Demo t={t.demo} onPush={(drive) => setPush((p) => ({ drive, count: p.count + 1 }))} />
          </div>
          <p className="mt-4 text-sm leading-6 text-muted lg:pl-[124px]">{t.hero.demo}</p>

          <Section index={0} id="repositories" title={t.repositories.title} body={t.repositories.body}>
            <Repositories t={t.repositories} />
          </Section>

          <Section index={1} id="github" title={t.github.title} body={t.github.body}>
            <div className="mt-10 grid gap-10 lg:grid-cols-[5fr_6fr] lg:gap-16">
              <ul className="self-start divide-y divide-line border-y border-line">
                {t.github.points.map((p) => (
                  <li key={p} className="py-4 leading-7">
                    {p}
                  </li>
                ))}
              </ul>
              <PullRequest t={t.github.pr} />
            </div>
          </Section>

          <Section index={2} id="terminals" title={t.terminals.title} body={t.terminals.body}>
            <div className="mt-10">
              <Terminals />
            </div>
          </Section>

          <Section index={3} id="tour" title={t.tour.title} body={t.tour.body}>
            <Tour t={t.tour} lang={lang} />
          </Section>

          <Section index={4} id="extensions" title={t.extensions.title} body={t.extensions.body}>
            <Extensions t={t.extensions} lang={lang} />
          </Section>

          <Section index={5} id="trust" title={t.trust.title}>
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

          <Section index={6} id="news" title={t.news.title(release.version)} body={t.news.body}>
            <div className="mt-10 max-w-[880px]">
              {release.notes?.[lang] ? (
                <Notes text={release.notes[lang]} />
              ) : (
                <p className="text-muted">{release.state === 'loading' ? t.news.loading : t.news.missing}</p>
              )}
            </div>
          </Section>

          <Section index={7} id="download" title={t.download.title} body={t.download.body(release.size)}>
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
          </Section>
        </div>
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
