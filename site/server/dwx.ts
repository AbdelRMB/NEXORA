/**
 * The file of an extension (`.dwx`), read as the application reads it (`docs/PLUGINS.md`). Runs on the server and in
 * the browser, where the page of the developers signs with it. The command that publishes the catalogue checks again.
 */

export const MAX_FILE = 8 * 1024 * 1024
const MAX_MANIFEST = 64 * 1024
const MAGIC = new TextEncoder().encode('NXEXT1\n')

export const PERMISSIONS = ['projects:read', 'git:read', 'notifications:send', 'storage:own', 'files:read:project']
const POINTS = ['commands', 'widgets', 'views', 'searchProviders', 'statusBarItems', 'settings']
const FIELDS = ['$schema', 'id', 'name', 'version', 'engine', 'description', 'author', 'license', 'permissions', 'contributes', 'titles', 'activationEvents']

export interface Manifest {
  id: string
  name: string
  nameFr: string
  version: string
  engine: string
  description: string
  author: string
  license: string
  permissions: string[]
}

export interface Package {
  manifest: Manifest
  /** The key of the author, as the application shows it. */
  fingerprint: string
}

/** What is wrong: `code` is translated by the page, `detail` names the field. */
export class Invalid extends Error {
  code: string
  detail: string
  constructor(code: string, detail = '') {
    super(detail ? `${code}: ${detail}` : code)
    this.code = code
    this.detail = detail
  }
}

type Bytes = Uint8Array<ArrayBuffer>
const hex = (bytes: ArrayBuffer) => Array.from(new Uint8Array(bytes), (b) => b.toString(16).padStart(2, '0')).join('')
export const sha256 = async (bytes: Bytes) => hex(await crypto.subtle.digest('SHA-256', bytes))

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null && !Array.isArray(v)
const isList = (v: unknown): v is string[] => Array.isArray(v) && v.every((i) => typeof i === 'string')

/** Control characters and marks that change the direction of the text around. */
const UNREADABLE = /[\p{Cc}\u202a-\u202e\u2066-\u2069\ufeff]/u
export const isLine = (v: unknown, max: number): v is string =>
  typeof v === 'string' && v.trim() !== '' && [...v].length <= max && !UNREADABLE.test(v)

const isId = (id: string) => id.length <= 100 && /^[a-z]([a-z0-9-]*[a-z0-9])?(\.[a-z]([a-z0-9-]*[a-z0-9])?){2,}$/.test(id)
const isName = (id: string) => /^[A-Za-z][A-Za-z0-9.-]{0,99}$/.test(id)
const isDomain = (d: string) =>
  d.length <= 253 && /^([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$/.test(d) && /[a-z][^.]*$/.test(d)

const VERSION = /^(0|[1-9]\d{0,8})\.(0|[1-9]\d{0,8})\.(0|[1-9]\d{0,8})$/

/** Whether `a` comes after `b`. */
export function isNewer(a: string, b: string): boolean {
  const [left, right] = [a.split('.').map(Number), b.split('.').map(Number)]
  const i = left.findIndex((n, at) => n !== right[at])
  return i >= 0 && left[i] > right[i]
}

export function readManifest(text: string): Manifest {
  if (new TextEncoder().encode(text).length > MAX_MANIFEST) throw new Invalid('manifest', 'size')
  let m: unknown
  try {
    m = JSON.parse(text)
  } catch {
    throw new Invalid('manifest', 'JSON')
  }
  if (!isRecord(m)) throw new Invalid('manifest', 'JSON')
  const wrong = (field: string) => new Invalid('manifest', field)
  const unknown = Object.keys(m).find((k) => !FIELDS.includes(k))
  if (unknown !== undefined) throw wrong(unknown.slice(0, 60))

  const { id, name, version, engine, description, author, license } = m
  if (typeof id !== 'string' || !isId(id) || /^(com|app)\.nexora\./.test(id)) throw wrong('id')
  if (!isLine(name, 60)) throw wrong('name')
  if (typeof version !== 'string' || !VERSION.test(version)) throw wrong('version')
  // The versions of the interface that the catalogue takes today.
  if (typeof engine !== 'string' || !/^\^1(\.[01](\.0)?)?$/.test(engine)) throw wrong('engine')
  if (!isLine(description, 200)) throw wrong('description')
  if (!isLine(author, 100)) throw wrong('author')
  if (!isLine(license, 60)) throw wrong('license')

  const permissions = m.permissions ?? []
  if (!isList(permissions)) throw wrong('permissions')
  const refused = permissions.find((p) => !PERMISSIONS.includes(p) && !(p.startsWith('network:') && isDomain(p.slice(8))))
  if (refused !== undefined) throw wrong(`permissions: ${refused.slice(0, 60)}`)

  const titles = m.titles ?? {}
  if (!isRecord(titles) || Object.keys(titles).length > 100) throw wrong('titles')
  for (const [key, title] of Object.entries(titles)) {
    const fine =
      isName(key) &&
      isRecord(title) &&
      Object.keys(title).every((k) => k === 'en' || k === 'fr') &&
      isLine(title.en, 60) &&
      (title.fr === undefined || title.fr === null || isLine(title.fr, 60))
    if (!fine) throw wrong(`titles: ${key.slice(0, 60)}`)
  }

  const contributes = m.contributes ?? {}
  if (!isRecord(contributes)) throw wrong('contributes')
  for (const [point, ids] of Object.entries(contributes)) {
    if (!POINTS.includes(point) || !isList(ids) || ids.length > 100) throw wrong(`contributes: ${point.slice(0, 60)}`)
    const bad = ids.find((i) => !(point === 'views' || point === 'commands') || !isName(i) || !i.startsWith(`${id}.`) || !Object.hasOwn(titles, i))
    if (bad !== undefined) throw wrong(`contributes: ${bad.slice(0, 60)}`)
  }
  const events = m.activationEvents ?? []
  if (!isList(events) || !events.every((e) => e === 'onStartup' || (/^on(View|Command):/.test(e) && isName(e.slice(e.indexOf(':') + 1))))) {
    throw wrong('activationEvents')
  }
  const own = Object.hasOwn(titles, id) ? (titles[id] as { fr?: string }) : undefined
  return { id, name, nameFr: own?.fr ?? name, version, engine, description, author, license, permissions: [...new Set(permissions)].sort() }
}

/** Checks that the code only asks for the four functions of NEXORA. */
export async function checkCode(code: Bytes): Promise<void> {
  let module: WebAssembly.Module
  try {
    module = await WebAssembly.compile(code)
  } catch {
    throw new Invalid('module', 'WebAssembly')
  }
  const foreign = WebAssembly.Module.imports(module).find((i) => i.module !== 'nexora' || !['read', 'call', 'answer', 'log'].includes(i.name))
  if (foreign) throw new Invalid('module', `${foreign.module}.${foreign.name}`.slice(0, 80))
  const exported = WebAssembly.Module.exports(module)
  if (!exported.some((e) => e.name === 'nexora_run' && e.kind === 'function')) throw new Invalid('module', 'nexora_run')
  if (!exported.some((e) => e.name === 'memory' && e.kind === 'memory')) throw new Invalid('module', 'memory')
}

/** Reads and checks a file. */
export async function open(file: Bytes): Promise<Package> {
  if (file.length > MAX_FILE) throw new Invalid('size')
  if (file.length < MAGIC.length + 8 + 96 || !MAGIC.every((b, i) => file[i] === b)) throw new Invalid('format')
  const signed = file.subarray(0, file.length - 64)
  const view = new DataView(file.buffer, file.byteOffset, file.byteLength)
  let at = MAGIC.length
  const part = () => {
    if (at + 4 > signed.length) throw new Invalid('format')
    const length = view.getUint32(at, true)
    at += 4 + length
    if (at > signed.length) throw new Invalid('format')
    return file.subarray(at - length, at)
  }
  const manifest = part()
  const code = part()
  const key = signed.subarray(at)
  if (key.length !== 32) throw new Invalid('format')
  const valid = await crypto.subtle
    .importKey('raw', key, 'Ed25519', false, ['verify'])
    .then((k) => crypto.subtle.verify('Ed25519', k, file.subarray(file.length - 64), signed))
    .catch(() => false)
  if (!valid) throw new Invalid('signature')
  let text: string
  try {
    text = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(manifest)
  } catch {
    throw new Invalid('manifest', 'UTF-8')
  }
  const read = readManifest(text)
  await checkCode(code)
  const digest = await sha256(key)
  return { manifest: read, fingerprint: digest.slice(0, 32).match(/.{4}/g)!.join(' ') }
}

/** The start of the PKCS #8 form of an Ed25519 key: the 32 secret bytes come after. */
const PKCS8 = [0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20]

/** A new author key: 64 hexadecimal digits, as the tools of NEXORA write it. */
export const newKey = () => hex(crypto.getRandomValues(new Uint8Array(32)).buffer)

/** Writes and signs a file. */
export async function pack(manifest: string, code: Bytes, secret: string): Promise<Bytes> {
  const digits = secret.trim()
  if (!/^[0-9a-f]{64}$/i.test(digits)) throw new Invalid('key')
  const seed = digits.match(/../g)!.map((b) => Number.parseInt(b, 16))
  const key = await crypto.subtle.importKey('pkcs8', new Uint8Array([...PKCS8, ...seed]), 'Ed25519', true, ['sign'])
  const { x } = await crypto.subtle.exportKey('jwk', key)
  const publicKey = Uint8Array.from(atob(x!.replaceAll('-', '+').replaceAll('_', '/')), (c) => c.charCodeAt(0))
  const text = new TextEncoder().encode(manifest)
  const length = (n: number) => new Uint8Array(new Uint32Array([n]).buffer)
  const join = (...parts: Uint8Array[]) => {
    const all = new Uint8Array(parts.reduce((n, p) => n + p.length, 0))
    let at = 0
    for (const p of parts) {
      all.set(p, at)
      at += p.length
    }
    return all
  }
  const signed = join(MAGIC, length(text.length), text, length(code.length), code, publicKey)
  const file = join(signed, new Uint8Array(await crypto.subtle.sign('Ed25519', key, signed)))
  await open(file)
  return file
}
