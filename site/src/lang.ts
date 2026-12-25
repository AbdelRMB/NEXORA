import { useEffect, useState } from 'react'

import type { Lang } from './copy'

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

/** The language of the page, and what changes it. */
export function useLang(title: (lang: Lang) => string): [Lang, () => void] {
  const [lang, setLang] = useState(firstLang)
  useEffect(() => {
    document.documentElement.lang = lang
    document.title = title(lang)
  }, [lang, title])
  const change = () => {
    const next = lang === 'fr' ? 'en' : 'fr'
    setLang(next)
    try {
      localStorage.setItem(KEY, next)
    } catch {
      // The choice then lasts as long as the page.
    }
  }
  return [lang, change]
}
