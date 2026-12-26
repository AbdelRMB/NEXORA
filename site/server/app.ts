import { existsSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { createServer, type IncomingMessage, type Server, type ServerResponse } from 'node:http'
import { join } from 'node:path'

import { openDatabase, type Status, type Submission, type User } from './db.ts'
import { Invalid, isLine, isNewer, MAX_FILE, open, sha256 } from './dwx.ts'
import { checkCode as findPeriod, newSecret } from './totp.ts'
import { checkPassword, hashPassword, hashToken, newToken } from './password.ts'

const HOUR = 3_600_000
const DAY = 24 * HOUR
const SESSION = { user: 30 * DAY, admin: 12 * HOUR }
const COOKIE = '__Host-nexora'
const MAX_JSON = 16 * 1024

export interface Options {
  /** Folder of the database and of the files. */
  data: string
  /** Address of the site: only its own pages can change something. */
  origin: string
  /** The catalogues the application reads: what is in them is online. */
  catalogues?: string[]
  now?: () => number
}

class Refusal extends Error {
  status: number
  code: string
  detail: string
  constructor(status: number, code: string, detail = '') {
    super(code)
    this.status = status
    this.code = code
    this.detail = detail
  }
}

interface Context {
  req: IncomingMessage
  res: ServerResponse
  ip: string
  user?: User
}

/** At most `max` tries by `key` in `span`. */
class Limits {
  private tries = new Map<string, number[]>()
  private now: () => number
  constructor(now: () => number) {
    this.now = now
  }
  take(key: string, max: number, span: number) {
    const since = this.now() - span
    const recent = (this.tries.get(key) ?? []).filter((t) => t > since)
    if (recent.length >= max) throw new Refusal(429, 'tooMany')
    recent.push(this.now())
    this.tries.set(key, recent)
  }
  forget(key: string) {
    this.tries.delete(key)
  }
  sweep() {
    for (const [key, tries] of this.tries) if ((tries.at(-1) ?? 0) < this.now() - DAY) this.tries.delete(key)
  }
}

async function readBody(req: IncomingMessage, max: number): Promise<Buffer<ArrayBuffer>> {
  if (Number(req.headers['content-length'] ?? 0) > max) throw new Refusal(413, 'size')
  const parts: Buffer[] = []
  let size = 0
  for await (const part of req as AsyncIterable<Buffer>) {
    size += part.length
    if (size > max) throw new Refusal(413, 'size')
    parts.push(part)
  }
  return Buffer.concat(parts)
}

function parse(bytes: Uint8Array): Record<string, unknown> {
  try {
    const value: unknown = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(bytes))
    if (typeof value === 'object' && value !== null && !Array.isArray(value)) return value as Record<string, unknown>
  } catch {
    // Said below.
  }
  throw new Refusal(400, 'request')
}

const isName = (v: unknown): v is string => typeof v === 'string' && /^[A-Za-z0-9][A-Za-z0-9_-]{2,29}$/.test(v)
const isEmail = (v: unknown): v is string => typeof v === 'string' && v.length <= 254 && /^[^\s@<>"]+@[^\s@<>"]+\.[^\s@<>"]+$/.test(v)

function newPassword(v: unknown): string {
  if (typeof v !== 'string' || [...v].length < 10 || v.length > 200) throw new Refusal(400, 'password')
  return v
}

/** Several lines of text, without what could change how it is read. */
function text(v: unknown, max: number, field: string): string {
  if (v === undefined || v === '') return ''
  if (typeof v !== 'string' || v.length > max || /[\p{Cc}\u202a-\u202e\u2066-\u2069\ufeff]/u.test(v.replace(/[\r\n\t]/g, ''))) {
    throw new Refusal(400, 'field', field)
  }
  return v.trim()
}

function sourceLink(v: unknown): string {
  const link = text(v, 300, 'source')
  if (link === '') return ''
  const url = URL.parse(link)
  if (!url || url.protocol !== 'https:' || url.username || url.password) throw new Refusal(400, 'field', 'source')
  return url.href
}

export function createApp(options: Options): Server {
  const now = options.now ?? Date.now
  const db = openDatabase(options.data)
  const limits = new Limits(now)
  const file = (id: number) => join(options.data, 'files', `${id}.dwx`)

  const all = <T>(sql: string, ...values: (string | number | null)[]) => db.prepare(sql).all(...values) as T[]
  const one = <T>(sql: string, ...values: (string | number | null)[]) => db.prepare(sql).get(...values) as T | undefined
  const run = (sql: string, ...values: (string | number | null)[]) => db.prepare(sql).run(...values)
  const record = (actor: string, action: string, target: string) =>
    run('INSERT INTO events (at, actor, action, target) VALUES (?, ?, ?, ?)', now(), actor, action, target)

  // --- What the application can install now

  interface Listed {
    id: string
    version: string
  }
  let online: Listed[] = []
  async function refresh() {
    try {
      const lists = await Promise.all(
        (options.catalogues ?? []).map(async (url) => {
          const answer = await fetch(url, { signal: AbortSignal.timeout(10_000), redirect: 'error' })
          // Nothing published there yet.
          if (answer.status === 404) return []
          const { payload } = (await answer.json()) as { payload: string }
          return (JSON.parse(payload) as { extensions: Listed[] }).extensions
        }),
      )
      online = lists.flat()
    } catch {
      // What was read last stays.
    }
  }
  const isOnline = (s: Submission) => online.some((e) => e.id === s.extension && e.version === s.version)

  // --- Sessions

  function cookie(ctx: Context, token: string, age: number) {
    ctx.res.setHeader('Set-Cookie', `${COOKIE}=${token}; Path=/; HttpOnly; Secure; SameSite=Strict; Max-Age=${Math.floor(age / 1000)}`)
  }
  function start(ctx: Context, user: User) {
    const token = newToken()
    const age = SESSION[user.role]
    run('DELETE FROM sessions WHERE expires_at <= ?', now())
    run('INSERT INTO sessions (token, user_id, expires_at) VALUES (?, ?, ?)', hashToken(token), user.id, now() + age)
    cookie(ctx, token, age)
  }
  function tokenOf(req: IncomingMessage) {
    const found = (req.headers.cookie ?? '').split(/;\s*/).find((c) => c.startsWith(`${COOKIE}=`))
    return found ? hashToken(found.slice(COOKIE.length + 1)) : ''
  }
  const userOf = (req: IncomingMessage) =>
    one<User>(
      'SELECT users.* FROM sessions JOIN users ON users.id = sessions.user_id WHERE token = ? AND expires_at > ? AND blocked = 0',
      tokenOf(req),
      now(),
    )
  function signedIn(ctx: Context): User {
    if (!ctx.user) throw new Refusal(401, 'signIn')
    return ctx.user
  }
  function admin(ctx: Context): User {
    const user = signedIn(ctx)
    if (user.role !== 'admin') throw new Refusal(403, 'forbidden')
    // A password alone does not open the administration.
    if (!user.totp) throw new Refusal(403, 'setup')
    return user
  }
  const me = (user: User) => ({ name: user.name, email: user.email, role: user.role, setup: user.role === 'admin' && !user.totp })

  /** Whether `code` is a code of `secret`, not used yet. */
  function useCode(user: User, secret: string, code: unknown): boolean {
    const period = findPeriod(secret, String(code), now())
    if (period === undefined || period <= user.totp_last) return false
    run('UPDATE users SET totp_last = ? WHERE id = ?', period, user.id)
    return true
  }

  // --- Submissions

  const shown = (s: Submission) => ({ ...s, user_id: undefined, permissions: JSON.parse(s.permissions) as string[], online: isOnline(s) })

  /** An identifier belongs to the first account that had it accepted, with its key. */
  function claim(extension: string, version: string, fingerprint: string, user: number | null) {
    const accepted = all<Submission>("SELECT * FROM submissions WHERE extension = ? AND status IN ('approved', 'removed')", extension)
    if (accepted.some((s) => s.user_id !== user)) throw new Refusal(409, 'taken')
    if (accepted.some((s) => s.fingerprint !== fingerprint)) throw new Refusal(409, 'otherKey')
    if (accepted.some((s) => !isNewer(version, s.version))) throw new Refusal(409, 'notNewer')
  }

  function close(s: Submission, status: Status, reason: string) {
    run('UPDATE submissions SET status = ?, reason = ?, decided_at = ? WHERE id = ?', status, reason, now(), s.id)
    if (status !== 'approved') rmSync(file(s.id), { force: true })
  }

  async function submit(ctx: Context) {
    const user = signedIn(ctx)
    limits.take(`submit ${user.id}`, 20, DAY)
    const waiting = one<{ n: number }>("SELECT count(*) AS n FROM submissions WHERE user_id = ? AND status = 'pending'", user.id)!.n
    if (waiting >= 5) throw new Refusal(409, 'tooManyPending')
    // The length of the form, the form in JSON, the file.
    const body = await readBody(ctx.req, 4 + MAX_JSON + MAX_FILE)
    const cut = body.length >= 4 ? 4 + body.readUInt32LE(0) : 0
    if (cut < 6 || cut > 4 + MAX_JSON || cut > body.length) throw new Refusal(400, 'request')
    const form = parse(body.subarray(4, cut))
    const bytes = new Uint8Array(body.subarray(cut))
    const { manifest, fingerprint } = await open(bytes)
    const french = form.french === undefined || form.french === '' ? manifest.description : form.french
    if (!isLine(french, 200)) throw new Refusal(400, 'field', 'french')
    const source = sourceLink(form.source)
    const note = text(form.note, 1000, 'note')
    claim(manifest.id, manifest.version, fingerprint, user.id)
    if (one("SELECT 1 FROM submissions WHERE user_id = ? AND extension = ? AND status = 'pending'", user.id, manifest.id)) {
      throw new Refusal(409, 'pending')
    }
    const digest = await sha256(bytes)
    const { lastInsertRowid } = run(
      `INSERT INTO submissions (user_id, extension, version, engine, name_en, name_fr, description_en, description_fr, author, license,
        permissions, fingerprint, size, sha256, source, note, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
      user.id,
      manifest.id,
      manifest.version,
      manifest.engine,
      manifest.name,
      manifest.nameFr,
      manifest.description,
      french,
      manifest.author,
      manifest.license,
      JSON.stringify(manifest.permissions),
      fingerprint,
      bytes.length,
      digest,
      source,
      note,
      now(),
    )
    const id = Number(lastInsertRowid)
    try {
      writeFileSync(file(id), bytes, { mode: 0o600 })
    } catch (e) {
      run('DELETE FROM submissions WHERE id = ?', id)
      throw e
    }
    return { id }
  }

  function download(ctx: Context, s: Submission) {
    if (!existsSync(file(s.id))) throw new Refusal(404, 'notFound')
    ctx.res.writeHead(200, {
      'Content-Type': 'application/octet-stream',
      'Content-Disposition': `attachment; filename="${s.extension}-${s.version}.dwx"`,
      'Cache-Control': 'no-store',
      'X-Content-Type-Options': 'nosniff',
    })
    ctx.res.end(readFileSync(file(s.id)))
  }

  /** The newest accepted version of each extension. */
  function accepted(): Submission[] {
    const newest = new Map<string, Submission>()
    for (const s of all<Submission>("SELECT * FROM submissions WHERE status = 'approved' ORDER BY id")) {
      const other = newest.get(s.extension)
      if (!other || isNewer(s.version, other.version)) newest.set(s.extension, s)
    }
    return [...newest.values()]
  }

  const find = (id: string) => {
    const s = one<Submission>('SELECT * FROM submissions WHERE id = ?', Number(id))
    if (!s) throw new Refusal(404, 'notFound')
    return s
  }

  // --- Ratings

  interface Rating {
    /** Average, in tenths: 10 to 50. */
    tenths: number
    count: number
  }
  /** By extension, without the accounts that are blocked. */
  function ratings(): Record<string, Rating> {
    const rows = all<Rating & { extension: string }>(
      `SELECT extension, CAST(round(avg(stars) * 10) AS INTEGER) AS tenths, count(*) AS count
       FROM ratings JOIN users ON users.id = ratings.user_id WHERE blocked = 0 GROUP BY extension ORDER BY extension`,
    )
    return Object.fromEntries(rows.map(({ extension, tenths, count }) => [extension, { tenths, count }]))
  }
  const isAuthor = (user: User, extension: string) =>
    one("SELECT 1 FROM submissions WHERE user_id = ? AND extension = ? AND status IN ('approved', 'removed')", user.id, extension) !== undefined

  // --- The addresses

  type Handler = (ctx: Context, param: string) => unknown
  const json = async (ctx: Context) => parse(await readBody(ctx.req, MAX_JSON))

  const routes: Record<string, Handler> = {
    'GET /api/me': (ctx) => ({ user: ctx.user ? me(ctx.user) : null }),

    'POST /api/register': async (ctx) => {
      const { name, email, password } = await json(ctx)
      if (!isName(name)) throw new Refusal(400, 'field', 'name')
      if (!isEmail(email)) throw new Refusal(400, 'field', 'email')
      const chosen = newPassword(password)
      limits.take(`register ${ctx.ip}`, 5, HOUR)
      if (one('SELECT 1 FROM users WHERE name = ?', name)) throw new Refusal(409, 'nameTaken')
      if (one('SELECT 1 FROM users WHERE email = ?', email)) throw new Refusal(409, 'emailTaken')
      const hash = await hashPassword(chosen)
      if (one('SELECT 1 FROM users WHERE name = ? OR email = ?', name, email)) throw new Refusal(409, 'nameTaken')
      run('INSERT INTO users (name, email, password, created_at) VALUES (?, ?, ?, ?)', name, email, hash, now())
      const user = one<User>('SELECT * FROM users WHERE name = ?', name)!
      start(ctx, user)
      return { user: me(user) }
    },

    'POST /api/login': async (ctx) => {
      const { login, password, code } = await json(ctx)
      if (typeof login !== 'string' || login.length > 254 || typeof password !== 'string' || password.length > 200) throw new Refusal(400, 'request')
      const account = `login ${login.toLowerCase()} ${ctx.ip}`
      limits.take(`login ${ctx.ip}`, 30, HOUR)
      limits.take(account, 10, HOUR / 4)
      const user = one<User>('SELECT * FROM users WHERE name = ?1 OR email = ?1', login)
      if (!(await checkPassword(password, user?.password)) || !user) throw new Refusal(401, 'credentials')
      if (user.blocked) throw new Refusal(403, 'blocked')
      if (user.totp) {
        if (code === undefined || code === '') throw new Refusal(401, 'code')
        limits.take(`code ${user.id}`, 20, HOUR)
        if (!useCode(user, user.totp, code)) throw new Refusal(401, 'wrongCode')
      }
      limits.forget(account)
      start(ctx, user)
      return { user: me(user) }
    },

    /** The codes of an administrator, asked at each sign in from then on. */
    'POST /api/codes': (ctx) => {
      const user = signedIn(ctx)
      if (user.role !== 'admin' || user.totp) throw new Refusal(403, 'forbidden')
      const secret = newSecret()
      run('UPDATE users SET totp_new = ? WHERE id = ?', secret, user.id)
      return { secret, link: `otpauth://totp/NEXORA:${encodeURIComponent(user.name)}?secret=${secret}&issuer=NEXORA` }
    },
    'POST /api/codes/confirm': async (ctx) => {
      const { code } = await json(ctx)
      const user = signedIn(ctx)
      limits.take(`code ${user.id}`, 20, HOUR)
      if (user.role !== 'admin' || user.totp || !user.totp_new) throw new Refusal(403, 'forbidden')
      if (!useCode(user, user.totp_new, code)) throw new Refusal(401, 'wrongCode')
      run('UPDATE users SET totp = totp_new, totp_new = NULL WHERE id = ?', user.id)
      record(user.name, 'codes', user.name)
      return {}
    },

    'POST /api/logout': (ctx) => {
      run('DELETE FROM sessions WHERE token = ?', tokenOf(ctx.req))
      cookie(ctx, '', 0)
      return {}
    },

    'POST /api/password': async (ctx) => {
      const user = signedIn(ctx)
      const { current, next } = await json(ctx)
      limits.take(`password ${user.id}`, 10, HOUR)
      const chosen = newPassword(next)
      if (!(await checkPassword(String(current).slice(0, 200), user.password))) throw new Refusal(403, 'credentials')
      run('UPDATE users SET password = ? WHERE id = ?', await hashPassword(chosen), user.id)
      run('DELETE FROM sessions WHERE user_id = ?', user.id)
      start(ctx, user)
      return {}
    },

    /** With the link an administrator gave. */
    'POST /api/reset': async (ctx) => {
      const { token, password } = await json(ctx)
      limits.take(`reset ${ctx.ip}`, 10, HOUR)
      const chosen = newPassword(password)
      const hash = hashToken(String(token))
      const reset = one<{ user_id: number }>('DELETE FROM resets WHERE token = ? AND expires_at > ? RETURNING user_id', hash, now())
      if (!reset) throw new Refusal(403, 'link')
      run('UPDATE users SET password = ? WHERE id = ?', await hashPassword(chosen), reset.user_id)
      run('DELETE FROM sessions WHERE user_id = ?', reset.user_id)
      return {}
    },

    'POST /api/delete-account': async (ctx) => {
      const user = signedIn(ctx)
      limits.take(`password ${user.id}`, 10, HOUR)
      const { password } = await json(ctx)
      if (!(await checkPassword(String(password).slice(0, 200), user.password))) throw new Refusal(403, 'credentials')
      if (user.role === 'admin') throw new Refusal(409, 'admin')
      // What was accepted stays in the catalogue, without its account.
      for (const s of all<Submission>("SELECT * FROM submissions WHERE user_id = ? AND status NOT IN ('approved', 'removed')", user.id)) {
        rmSync(file(s.id), { force: true })
        run('DELETE FROM submissions WHERE id = ?', s.id)
      }
      run("UPDATE submissions SET note = '' WHERE user_id = ?", user.id)
      run('DELETE FROM users WHERE id = ?', user.id)
      cookie(ctx, '', 0)
      return {}
    },

    'GET /api/submissions': (ctx) => ({
      submissions: all<Submission>('SELECT * FROM submissions WHERE user_id = ? ORDER BY id DESC', signedIn(ctx).id).map(shown),
    }),
    'POST /api/submissions': submit,
    'GET /api/submissions/:id/file': (ctx, id) => {
      const user = signedIn(ctx)
      const s = find(id)
      if (s.user_id !== user.id && user.role !== 'admin') throw new Refusal(404, 'notFound')
      download(ctx, s)
    },
    /** By its author: before the answer, or out of the catalogue. */
    'POST /api/submissions/:id/withdraw': (ctx, id) => {
      const user = signedIn(ctx)
      const s = find(id)
      if (s.user_id !== user.id) throw new Refusal(404, 'notFound')
      if (s.status !== 'pending' && s.status !== 'approved') throw new Refusal(409, 'decided')
      close(s, s.status === 'pending' ? 'withdrawn' : 'removed', '')
      return {}
    },

    'GET /api/admin': async (ctx) => {
      admin(ctx)
      await refresh()
      return {
        submissions: all<Submission & { user: string | null }>(
          `SELECT submissions.*, users.name AS user FROM submissions LEFT JOIN users ON users.id = submissions.user_id
           WHERE status <> 'withdrawn' ORDER BY status = 'pending' DESC, submissions.id DESC LIMIT 500`,
        ).map(shown),
        users: all(
          `SELECT id, name, email, role, blocked, created_at, (SELECT count(*) FROM submissions WHERE user_id = users.id) AS submissions
           FROM users ORDER BY id DESC LIMIT 1000`,
        ),
        events: all('SELECT at, actor, action, target FROM events ORDER BY id DESC LIMIT 100'),
      }
    },
    'POST /api/admin/submissions/:id': async (ctx, id) => {
      const { decision, reason } = await json(ctx)
      const actor = admin(ctx)
      const s = find(id)
      const why = text(reason, 1000, 'reason')
      if (decision === 'approve' && s.status === 'pending') {
        claim(s.extension, s.version, s.fingerprint, s.user_id)
        close(s, 'approved', '')
      } else if (decision === 'refuse' && s.status === 'pending') {
        if (why === '') throw new Refusal(400, 'field', 'reason')
        close(s, 'refused', why)
      } else if (decision === 'remove' && s.status === 'approved') {
        if (why === '') throw new Refusal(400, 'field', 'reason')
        close(s, 'removed', why)
      } else throw new Refusal(409, 'decided')
      record(actor.name, decision, `${s.extension} ${s.version}`)
      return {}
    },
    'POST /api/admin/users/:id': async (ctx, id) => {
      const { action } = await json(ctx)
      const actor = admin(ctx)
      const user = one<User>('SELECT * FROM users WHERE id = ?', Number(id))
      if (!user) throw new Refusal(404, 'notFound')
      if (user.role === 'admin') throw new Refusal(409, 'admin')
      let link: string | undefined
      if (action === 'block' || action === 'unblock') {
        run('UPDATE users SET blocked = ? WHERE id = ?', action === 'block' ? 1 : 0, user.id)
        if (action === 'block') run('DELETE FROM sessions WHERE user_id = ?', user.id)
      } else if (action === 'reset') {
        const token = newToken()
        run('DELETE FROM resets WHERE user_id = ? OR expires_at <= ?', user.id, now())
        run('INSERT INTO resets (token, user_id, expires_at) VALUES (?, ?, ?)', hashToken(token), user.id, now() + DAY)
        // After the `#`, a browser sends it to no server.
        link = `${options.origin}/account/#reset=${token}`
      } else throw new Refusal(400, 'request')
      record(actor.name, action, user.name)
      return { link }
    },

    /** Read by `publish.ts`, which checks, signs and publishes. */
    'GET /api/catalogue/accepted.json': () => ({
      extensions: accepted().map((s) => ({ file: `${s.extension}-${s.version}.dwx`, size: s.size, sha256: s.sha256, french: s.description_fr })),
      ratings: ratings(),
    }),
    'GET /api/catalogue/:file': (ctx, name) => {
      const s = accepted().find((a) => `${a.extension}-${a.version}.dwx` === name)
      if (!s) throw new Refusal(404, 'notFound')
      download(ctx, s)
    },
    'GET /api/extensions': (ctx) => {
      const { user } = ctx
      const given = ratings()
      const mine = new Map(
        user ? all<{ extension: string; stars: number }>('SELECT extension, stars FROM ratings WHERE user_id = ?', user.id).map((r) => [r.extension, r.stars]) : [],
      )
      return {
        extensions: online.map((e) => ({
          ...e,
          rating: given[e.id] ?? null,
          mine: mine.get(e.id) ?? 0,
          canRate: user !== undefined && !isAuthor(user, e.id),
        })),
      }
    },
    /** One rating by account and extension; 0 takes it back. */
    'POST /api/extensions/:file/rating': async (ctx, extension) => {
      const { stars } = await json(ctx)
      const user = signedIn(ctx)
      limits.take(`rate ${user.id}`, 50, DAY)
      if (typeof stars !== 'number' || !Number.isInteger(stars) || stars < 0 || stars > 5) throw new Refusal(400, 'request')
      if (stars === 0) run('DELETE FROM ratings WHERE extension = ? AND user_id = ?', extension, user.id)
      else {
        if (!online.some((e) => e.id === extension)) throw new Refusal(404, 'notFound')
        if (isAuthor(user, extension)) throw new Refusal(403, 'own')
        run(
          `INSERT INTO ratings (extension, user_id, stars, at) VALUES (?, ?, ?, ?)
           ON CONFLICT (extension, user_id) DO UPDATE SET stars = excluded.stars, at = excluded.at`,
          extension,
          user.id,
          stars,
          now(),
        )
      }
      return { rating: ratings()[extension] ?? null }
    },
  }

  const patterns = Object.entries(routes).map(([key, handler]) => {
    const [method, path] = key.split(' ')
    const pattern = path.replace(/\./g, '\\.').replace(':id', '(\\d{1,12})').replace(':file', '([a-z0-9.-]{1,150})')
    return { method, pattern: new RegExp(`^${pattern}$`), handler }
  })

  async function answer(ctx: Context) {
    const { req, res } = ctx
    const path = (req.url ?? '').split('?')[0]
    const method = req.method ?? 'GET'
    const route = patterns.find((r) => r.method === method && r.pattern.test(path))
    if (!route) throw new Refusal(404, 'notFound')
    if (method !== 'GET' && (req.headers.origin !== options.origin || req.headers['x-nexora'] !== '1')) throw new Refusal(403, 'origin')
    limits.take(`all ${ctx.ip}`, 600, 60_000)
    ctx.user = userOf(req)
    const result = await route.handler(ctx, route.pattern.exec(path)![1] ?? '')
    if (res.headersSent) return
    send(res, 200, result)
  }
  function send(res: ServerResponse, status: number, body: unknown) {
    res.writeHead(status, { 'Content-Type': 'application/json; charset=utf-8', 'Cache-Control': 'no-store', 'X-Content-Type-Options': 'nosniff' })
    res.end(JSON.stringify(body))
  }

  const server = createServer((req, res) => {
    // Set by nginx, the only one that reaches this port.
    const ip = String(req.headers['x-real-ip'] ?? req.socket.remoteAddress)
    answer({ req, res, ip }).catch((e: unknown) => {
      const known = e instanceof Refusal ? e : e instanceof Invalid ? new Refusal(400, e.code, e.detail) : undefined
      if (!known) console.error(e)
      if (res.headersSent) return res.destroy()
      // The rest of a refused file is not read.
      if (!req.complete) res.setHeader('Connection', 'close')
      send(res, known?.status ?? 500, { error: known?.code ?? 'internal', detail: known?.detail ?? '' })
    })
  })
  server.requestTimeout = 120_000
  server.headersTimeout = 15_000
  void refresh()
  const timer = setInterval(() => {
    limits.sweep()
    void refresh()
  }, 5 * 60_000).unref()
  server.on('close', () => {
    clearInterval(timer)
    db.close()
  })
  return server
}
