import { Languages } from 'lucide-react'

import { copies, type Lang } from '../copy'

const links = ['repositories', 'github', 'terminals', 'extensions', 'news'] as const

/** `home`: on the page of the product, where the links are places of the page. */
export function Header({ lang, onLang, home = false }: { lang: Lang; onLang: () => void; home?: boolean }) {
  const t = copies[lang].nav
  const at = home ? '' : '/'
  return (
    <header className="sticky top-0 z-20 border-b border-line bg-page">
      <nav aria-label={t.label} className="mx-auto flex h-16 max-w-[1248px] items-center gap-8 px-4 md:px-6">
        <a href={home ? '#top' : '/'} className="display flex items-center gap-2.5 text-[17px]">
          <img src="/icon.svg" alt="" width={28} height={28} />
          <span className="max-[430px]:sr-only">NEXORA</span>
        </a>
        <div className="hidden gap-6 text-sm text-muted lg:flex">
          {links.map((id) => (
            <a key={id} href={`${at}#${id}`} className="transition-colors duration-150 hover:text-fg">
              {t[id]}
            </a>
          ))}
        </div>
        <div className="ml-auto flex items-center gap-1 md:gap-2">
          <button
            type="button"
            onClick={onLang}
            title={t.language}
            aria-label={t.language}
            className="flex h-9 items-center gap-2 rounded-lg px-3 text-sm text-muted transition-colors duration-150 hover:bg-raised hover:text-fg"
          >
            <Languages size={16} strokeWidth={1.5} />
            {lang === 'fr' ? 'EN' : 'FR'}
          </button>
          <a href="/account/" className="flex h-9 items-center rounded-lg px-3 text-sm text-muted transition-colors duration-150 hover:bg-raised hover:text-fg">
            {t.account}
          </a>
          <a
            href={`${at}#download`}
            className="flex h-9 items-center rounded-lg bg-fg px-4 text-sm font-medium text-page transition-colors duration-150 hover:bg-white"
          >
            {t.download}
          </a>
        </div>
      </nav>
    </header>
  )
}
