import { useEffect, useState } from 'react'

import type { Lang } from './copy'

export interface Release {
  version: string
  notes?: Record<Lang, string>
  state: 'loading' | 'ready' | 'missing'
}

const FALLBACK = '0.1.0-alpha.4'

/** Reads the signed manifest the application reads, so the page follows every release. */
export function useRelease(): Release {
  const [release, setRelease] = useState<Release>({ version: FALLBACK, state: 'loading' })
  useEffect(() => {
    const abort = new AbortController()
    fetch('/beta.json', { signal: abort.signal })
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(String(r.status)))))
      .then((manifest: { payload: string }) => {
        const { version, notes } = JSON.parse(manifest.payload)
        // The version becomes a file name: only what a version can hold.
        if (typeof version !== 'string' || !/^\d+\.\d+\.\d+(-[a-z]+\.\d+)?$/.test(version)) throw new Error('version')
        setRelease({ version, notes, state: 'ready' })
      })
      .catch(() => {
        if (!abort.signal.aborted) setRelease({ version: FALLBACK, state: 'missing' })
      })
    return () => abort.abort()
  }, [])
  return release
}

export const installer = (version: string, scope: 'user' | 'machine') =>
  `/nexora-${version}-x64-${scope === 'user' ? 'user-setup' : 'setup'}.exe`
