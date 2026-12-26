/**
 * Signs the catalogue of the extensions accepted on the site: `community.json` and its `.dwx` files, in OUT.
 *
 *     node publish.ts < key
 *
 * Started by `nexora-extensions-publish` on the server. AUTHORS keeps the key of the author of each identifier: an
 * extension never changes author, even if the site says so.
 */
import { createPrivateKey, sign } from 'node:crypto'
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'

import { isLine, MAX_FILE, open, sha256 } from './dwx.ts'

interface Accepted {
  file: string
  size: number
  sha256: string
  french: string
}
interface Rating {
  tenths: number
  count: number
}
export interface Job {
  api: string
  out: string
  authors: string
  /** The secret key, in PEM. */
  key: string
}

export async function publish({ api, out, authors, key }: Job): Promise<string[]> {
  const secret = createPrivateKey(key)
  if (secret.asymmetricKeyType !== 'ed25519') throw new Error('not an Ed25519 key')
  const known: Record<string, string> = existsSync(authors) ? JSON.parse(readFileSync(authors, 'utf8')) : {}
  const get = async (path: string) => {
    const answer = await fetch(`${api}/api/catalogue/${path}`, { redirect: 'error', signal: AbortSignal.timeout(30_000) })
    if (!answer.ok) throw new Error(`${path}: status ${answer.status}`)
    return answer
  }
  const { extensions, ratings = {} } = (await (await get('accepted.json')).json()) as { extensions: Accepted[]; ratings?: Record<string, Rating> }
  if (!Array.isArray(extensions) || extensions.length > 1000) throw new Error('not a list')

  const listed = []
  for (const entry of extensions) {
    if (!/^[a-z0-9][a-z0-9.-]{0,140}\.dwx$/.test(entry.file)) throw new Error('not a file name')
    const bytes = new Uint8Array(await (await get(entry.file)).arrayBuffer())
    const digest = await sha256(bytes)
    if (bytes.length > MAX_FILE || digest !== entry.sha256) throw new Error(`${entry.file}: not the file accepted`)
    const { manifest, fingerprint } = await open(bytes)
    const file = `${manifest.id}-${manifest.version}.dwx`
    if (file !== entry.file || !isLine(entry.french, 200)) throw new Error(`${entry.file}: not what was accepted`)
    if ((known[manifest.id] ??= fingerprint) !== fingerprint) throw new Error(`${file}: signed by another author than before`)
    writeFileSync(join(out, file), bytes)
    listed.push({
      id: manifest.id,
      name: { en: manifest.name, fr: manifest.nameFr },
      version: manifest.version,
      engine: manifest.engine,
      author: manifest.author,
      description: { en: manifest.description, fr: entry.french },
      permissions: manifest.permissions,
      file: { file, size: bytes.length, sha256: digest },
    })
  }
  if (new Set(listed.map((e) => e.id)).size !== listed.length) throw new Error('the same identifier twice')
  // Those of the extensions of NEXORA too: they are in another catalogue.
  const rated = Object.entries(ratings).map(([id, { tenths, count }]) => {
    const whole = Number.isInteger(tenths) && Number.isInteger(count)
    if (!/^[a-z0-9.-]{1,100}$/.test(id) || !whole || tenths < 10 || tenths > 50 || count < 1) throw new Error('not a rating')
    return [id, { tenths, count }]
  })
  // As `nexora_updates::catalogue` reads it.
  const payload = JSON.stringify({ kind: 'extensions', extensions: listed, ratings: Object.fromEntries(rated) }, null, 2)
  const signature = sign(null, Buffer.from(payload), secret).toString('hex')
  const catalogue = JSON.stringify({ payload, signature }, null, 2)
  if (Buffer.byteLength(catalogue) > 1024 * 1024) throw new Error('catalogue too large')
  writeFileSync(join(out, 'community.json'), catalogue)
  writeFileSync(join(out, 'authors.json'), JSON.stringify(known, null, 2))
  return listed.map((e) => `${e.id} ${e.version}`)
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const { API, OUT, AUTHORS } = process.env
  const names = await publish({ api: API!, out: OUT!, authors: AUTHORS!, key: readFileSync(0, 'utf8') })
  for (const name of names) console.log(name)
  console.log(`${names.length} in the catalogue`)
}
