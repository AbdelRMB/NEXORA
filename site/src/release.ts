import { useEffect, useState } from 'react'

import type { Lang } from './copy'

export interface Release {
  version: string
  /** Size of the installer, in megabytes. */
  size: number
  notes?: Record<Lang, string>
  state: 'loading' | 'ready' | 'missing'
}

const FALLBACK: Release = { version: '0.1.0-alpha.22', size: 14, state: 'loading' }

async function read(file: string, signal: AbortSignal): Promise<Release> {
  const answer = await fetch(file, { signal })
  if (!answer.ok) throw new Error(String(answer.status))
  const manifest: { payload: string } = await answer.json()
  const { version, notes, installers } = JSON.parse(manifest.payload)
  // The version becomes a file name: only what a version can hold.
  if (typeof version !== 'string' || !/^\d+\.\d+\.\d+(-[a-z]+\.\d+)?$/.test(version)) throw new Error('version')
  const bytes = Number(installers?.user?.size)
  return { version, notes, size: bytes > 0 ? Math.round(bytes / 1e6) : FALLBACK.size, state: 'ready' }
}

/**
 * Reads the signed manifests the application reads, so the page follows every release: the stable version as soon
 * as there is one, the beta until then.
 */
export function useRelease(): Release {
  const [release, setRelease] = useState(FALLBACK)
  useEffect(() => {
    const abort = new AbortController()
    read('/latest.json', abort.signal)
      .catch(() => read('/beta.json', abort.signal))
      .then(setRelease)
      .catch(() => {
        if (!abort.signal.aborted) setRelease({ ...FALLBACK, state: 'missing' })
      })
    return () => abort.abort()
  }, [])
  return release
}

export const isBeta = (version: string) => version.includes('-') || version.startsWith('0.')

export const installer = (version: string, scope: 'user' | 'machine') =>
  `/nexora-${version}-x64-${scope === 'user' ? 'user-setup' : 'setup'}.exe`
