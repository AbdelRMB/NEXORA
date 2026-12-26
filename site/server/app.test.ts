import assert from 'node:assert/strict'
import { generateKeyPairSync, verify } from 'node:crypto'
import { DatabaseSync } from 'node:sqlite'
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import type { AddressInfo } from 'node:net'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { after, before, test } from 'node:test'

import { createApp } from './app.ts'
import { openDatabase } from './db.ts'
import { Invalid, newKey, open, pack } from './dwx.ts'
import { publish } from './publish.ts'
import { codeAt } from './totp.ts'

const ORIGIN = 'https://site.example'
const data = mkdtempSync(join(tmpdir(), 'nexora-site-'))
let base = ''
let clock = Date.now()
/** What the application can install. */
const online = { payload: JSON.stringify({ extensions: [{ id: 'app.nexora.todos', version: '1.0.0' }, { id: 'com.rated.tool', version: '1.0.0' }] }) }
const updates = createServer((_, res) => res.end(JSON.stringify(online)))
await new Promise<void>((done) => updates.listen(0, '127.0.0.1', done))
const catalogues = [`http://127.0.0.1:${(updates.address() as AddressInfo).port}/`]
const server = createApp({ data, origin: ORIGIN, catalogues, now: () => clock })

before(async () => {
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done))
  base = `http://127.0.0.1:${(server.address() as AddressInfo).port}`
})
after(async () => {
  server.closeAllConnections()
  await new Promise((done) => server.close(done))
  updates.closeAllConnections()
  updates.close()
  rmSync(data, { recursive: true, force: true })
})

/** A module with `memory` and `nexora_run(i32)`, and nothing else. */
const CODE = new Uint8Array([
  0, 97, 115, 109, 1, 0, 0, 0, 1, 5, 1, 96, 1, 127, 0, 3, 2, 1, 0, 5, 3, 1, 0, 1, 7, 23, 2, 6, 109, 101, 109, 111, 114, 121, 2, 0, 10, 110,
  101, 120, 111, 114, 97, 95, 114, 117, 110, 0, 0, 10, 4, 1, 2, 0, 11,
])
const manifest = (id: string, version: string, more = {}) =>
  JSON.stringify({ id, name: 'Tool', version, engine: '^1.1', description: 'A tool.', author: 'Ines', license: 'MIT', permissions: ['projects:read'], ...more })

let visitor = 0
class Browser {
  cookie = ''
  ip = `10.0.0.${++visitor}`
  async send(method: string, path: string, body?: unknown, headers: Record<string, string> = {}) {
    const answer = await fetch(base + path, {
      method,
      body: body === undefined ? undefined : body instanceof Uint8Array ? (body as Uint8Array<ArrayBuffer>) : JSON.stringify(body),
      headers: { Cookie: this.cookie, 'X-Real-IP': this.ip, Origin: ORIGIN, 'X-Nexora': '1', ...headers },
    })
    const set = answer.headers.get('set-cookie')
    if (set) this.cookie = set.split(';')[0]
    return answer
  }
  async expect(status: number, method: string, path: string, body?: unknown, headers?: Record<string, string>) {
    const answer = await this.send(method, path, body, headers)
    const value = (await answer.json()) as Record<string, any>
    assert.equal(answer.status, status, JSON.stringify(value))
    return value
  }
  submit(status: number, file: Uint8Array, form: object = { french: 'Un outil.' }) {
    const text = Buffer.from(JSON.stringify(form))
    const length = Buffer.alloc(4)
    length.writeUInt32LE(text.length)
    return this.expect(status, 'POST', '/api/submissions', new Uint8Array(Buffer.concat([length, text, file])))
  }
}
async function register(name: string) {
  const browser = new Browser()
  await browser.expect(200, 'POST', '/api/register', { name, email: `${name}@example.com`, password: 'a long password' })
  return browser
}
const secrets = new Map<string, string>()
const codeOf = (secret: string) => codeAt(secret, Math.floor(clock / 30_000))

async function makeAdmin(name: string) {
  const browser = await register(name)
  const db = openDatabase(data)
  db.prepare("UPDATE users SET role = 'admin' WHERE name = ?").run(name)
  db.close()
  assert.equal((await browser.expect(403, 'GET', '/api/admin')).error, 'setup')
  const { secret } = await browser.expect(200, 'POST', '/api/codes', {})
  await browser.expect(401, 'POST', '/api/codes/confirm', { code: 'abcdef' })
  await browser.expect(200, 'POST', '/api/codes/confirm', { code: codeOf(secret) })
  secrets.set(name, secret)
  return browser
}

test('a file opens only as it was signed', async () => {
  const file = await pack(manifest('com.example.tool', '1.0.0'), CODE, newKey())
  assert.equal((await open(file)).manifest.id, 'com.example.tool')
  const changed = file.slice()
  changed[40] ^= 1
  await assert.rejects(open(changed), (e: Invalid) => e.code === 'signature')
  await assert.rejects(open(file.slice(0, 60)), (e: Invalid) => e.code === 'format')
})

test('a manifest out of the rules is refused', async () => {
  const refused = [
    { id: 'com.nexora.tool' },
    { id: 'tool' },
    { version: '1' },
    { engine: '^2' },
    { surprise: true },
    { permissions: ['git:write'] },
    { permissions: ['network:*.example.com'] },
    { name: 'a\u202eb' },
    { contributes: { views: ['com.other.page'] } },
    { contributes: { widgets: ['com.example.tool.widget'] } },
  ]
  for (const change of refused) {
    await assert.rejects(pack(manifest('com.example.tool', '1.0.0', change), CODE, newKey()), (e: Invalid) => e.code === 'manifest', JSON.stringify(change))
  }
  await assert.rejects(pack(manifest('com.example.tool', '1.0.0'), new Uint8Array([1, 2]), newKey()), (e: Invalid) => e.code === 'module')
})

test('from the account to the catalogue', async () => {
  const author = await register('ines')
  const admin = await makeAdmin('boss')
  const key = newKey()
  const file = await pack(manifest('com.ines.tool', '1.0.0'), CODE, key)
  const { id } = await author.submit(200, file, { french: 'Un outil.', source: 'https://example.com/tool', note: 'Hello' })
  assert.equal((await author.submit(409, file)).error, 'pending')

  const list = '/api/catalogue/accepted.json'
  assert.deepEqual((await author.expect(200, 'GET', list)).extensions, [])
  // Only an administrator sees and decides.
  await author.expect(403, 'GET', '/api/admin')
  await author.expect(403, 'POST', `/api/admin/submissions/${id}`, { decision: 'approve' })
  await new Browser().expect(401, 'POST', `/api/admin/submissions/${id}`, { decision: 'approve' })
  const other = await register('noah')
  await other.expect(404, 'GET', `/api/submissions/${id}/file`)
  await other.expect(404, 'POST', `/api/submissions/${id}/withdraw`)
  await other.expect(404, 'GET', '/api/catalogue/com.ines.tool-1.0.0.dwx')

  const seen = await admin.expect(200, 'GET', '/api/admin')
  assert.equal(seen.submissions[0].user, 'ines')
  assert.ok(!JSON.stringify(seen).includes('"password"'))
  await admin.expect(200, 'POST', `/api/admin/submissions/${id}`, { decision: 'approve' })
  await admin.expect(409, 'POST', `/api/admin/submissions/${id}`, { decision: 'refuse', reason: 'late' })
  const [entry] = (await author.expect(200, 'GET', list)).extensions
  assert.equal(entry.file, 'com.ines.tool-1.0.0.dwx')
  const got = await new Browser().send('GET', `/api/catalogue/${entry.file}`)
  assert.deepEqual(new Uint8Array(await got.arrayBuffer()), file)

  // The identifier stays with its account and its key, and versions go up.
  assert.equal((await other.submit(409, await pack(manifest('com.ines.tool', '2.0.0'), CODE, key))).error, 'taken')
  assert.equal((await author.submit(409, await pack(manifest('com.ines.tool', '2.0.0'), CODE, newKey()))).error, 'otherKey')
  assert.equal((await author.submit(409, file)).error, 'notNewer')
  const next = await author.submit(200, await pack(manifest('com.ines.tool', '1.10.0'), CODE, key))
  assert.equal((await admin.expect(400, 'POST', `/api/admin/submissions/${next.id}`, { decision: 'refuse' })).detail, 'reason')
  await admin.expect(200, 'POST', `/api/admin/submissions/${next.id}`, { decision: 'refuse', reason: 'It does nothing.' })
  const mine = (await author.expect(200, 'GET', '/api/submissions')).submissions
  assert.deepEqual([mine[0].status, mine[0].reason, mine[1].status], ['refused', 'It does nothing.', 'approved'])

  await author.expect(200, 'POST', `/api/submissions/${id}/withdraw`)
  assert.deepEqual((await author.expect(200, 'GET', list)).extensions, [])
  assert.equal((await other.submit(409, await pack(manifest('com.ines.tool', '3.0.0'), CODE, key))).error, 'taken')
})

test('two accounts with the same identifier: the first accepted has it', async () => {
  const [a, b, admin] = [await register('first'), await register('second'), await makeAdmin('judge')]
  const one = await a.submit(200, await pack(manifest('com.shared.tool', '1.0.0'), CODE, newKey()))
  const two = await b.submit(200, await pack(manifest('com.shared.tool', '1.0.0'), CODE, newKey()))
  await admin.expect(200, 'POST', `/api/admin/submissions/${two.id}`, { decision: 'approve' })
  assert.equal((await admin.expect(409, 'POST', `/api/admin/submissions/${one.id}`, { decision: 'approve' })).error, 'taken')
})

test('the codes are those of RFC 6238', () => {
  // The key of its test vectors, "12345678901234567890".
  const example = 'GEZDGNBVGY3TQOJQ'.repeat(2)
  assert.deepEqual([59, 1111111109, 20000000000].map((s) => codeAt(example, Math.floor(s / 30))), ['287082', '081804', '353130'])
})

test('what was accepted is signed, and keeps its author', async () => {
  const [author, admin] = [await register('publisher'), await makeAdmin('chief')]
  const file = await pack(manifest('com.publisher.tool', '1.0.0'), CODE, newKey())
  const { id } = await author.submit(200, file)
  await admin.expect(200, 'POST', `/api/admin/submissions/${id}`, { decision: 'approve' })
  const { privateKey, publicKey } = generateKeyPairSync('ed25519')
  const key = privateKey.export({ format: 'pem', type: 'pkcs8' }).toString()
  const out = join(data, 'out')
  mkdirSync(out)
  const authors = join(data, 'authors.json')
  assert.ok((await publish({ api: base, out, authors, key })).includes('com.publisher.tool 1.0.0'))
  const { payload, signature } = JSON.parse(readFileSync(join(out, 'community.json'), 'utf8'))
  assert.ok(verify(null, Buffer.from(payload), publicKey, Buffer.from(signature, 'hex')))
  assert.ok(readdirSync(out).includes('com.publisher.tool-1.0.0.dwx'))
  writeFileSync(authors, JSON.stringify({ 'com.publisher.tool': 'another key' }))
  await assert.rejects(publish({ api: base, out, authors, key }), /another author/)
})

test('an extension is rated once by each account, never by its author', async () => {
  const [author, one, two, admin] = [await register('rated'), await register('rater1'), await register('rater2'), await makeAdmin('umpire')]
  const { id } = await author.submit(200, await pack(manifest('com.rated.tool', '1.0.0'), CODE, newKey()))
  await admin.expect(200, 'POST', `/api/admin/submissions/${id}`, { decision: 'approve' })
  const rate = '/api/extensions/com.rated.tool/rating'
  assert.equal((await author.expect(403, 'POST', rate, { stars: 5 })).error, 'own')
  await new Browser().expect(401, 'POST', rate, { stars: 5 })
  for (const stars of [6, -1, 2.5, '5', null]) await one.expect(400, 'POST', rate, { stars })
  await one.expect(404, 'POST', '/api/extensions/com.unknown.tool/rating', { stars: 5 })
  await one.expect(200, 'POST', rate, { stars: 1 })
  assert.deepEqual((await one.expect(200, 'POST', rate, { stars: 5 })).rating, { tenths: 50, count: 1 })
  assert.deepEqual((await two.expect(200, 'POST', rate, { stars: 4 })).rating, { tenths: 45, count: 2 })
  await two.expect(200, 'POST', '/api/extensions/app.nexora.todos/rating', { stars: 3 })

  const seen = async (browser: Browser) => (await browser.expect(200, 'GET', '/api/extensions')).extensions[1]
  assert.deepEqual([(await seen(two)).mine, (await seen(two)).canRate], [4, true])
  assert.deepEqual([(await seen(author)).mine, (await seen(author)).canRate], [0, false])
  assert.equal((await seen(new Browser())).canRate, false)

  // The signed catalogue carries them.
  const out = mkdtempSync(join(data, 'rated-'))
  const key = generateKeyPairSync('ed25519').privateKey.export({ format: 'pem', type: 'pkcs8' }).toString()
  await publish({ api: base, out, authors: join(out, 'authors.json'), key })
  const { ratings } = JSON.parse(JSON.parse(readFileSync(join(out, 'community.json'), 'utf8')).payload)
  assert.deepEqual(ratings, { 'app.nexora.todos': { tenths: 30, count: 1 }, 'com.rated.tool': { tenths: 45, count: 2 } })

  // A blocked account counts no more, nor one that left.
  const { users } = await admin.expect(200, 'GET', '/api/admin')
  await admin.expect(200, 'POST', `/api/admin/users/${users.find((u: { name: string }) => u.name === 'rater2').id}`, { action: 'block' })
  assert.deepEqual((await seen(one)).rating, { tenths: 50, count: 1 })
  await one.expect(200, 'POST', '/api/delete-account', { password: 'a long password' })
  assert.equal((await seen(author)).rating, null)
})

test('a rating is taken back', async () => {
  const browser = await register('fickle')
  const rate = '/api/extensions/app.nexora.todos/rating'
  await browser.expect(200, 'POST', rate, { stars: 2 })
  await browser.expect(200, 'POST', rate, { stars: 0 })
  assert.equal((await browser.expect(200, 'GET', '/api/extensions')).extensions[0].mine, 0)
})

test('the database of the first version gets the ratings', () => {
  const folder = mkdtempSync(join(data, 'old-'))
  openDatabase(folder).close()
  const old = new DatabaseSync(join(folder, 'site.db'))
  old.exec('DROP TABLE ratings; PRAGMA user_version = 1')
  old.prepare("INSERT INTO users (name, email, password, created_at) VALUES ('kept', 'kept@example.com', 'x', 1)").run()
  old.close()
  const db = openDatabase(folder)
  assert.equal((db.prepare('SELECT count(*) AS n FROM ratings').get() as { n: number }).n, 0)
  assert.ok(db.prepare("SELECT 1 FROM users WHERE name = 'kept'").get())
  db.close()
})

test('another site changes nothing', async () => {
  const browser = await register('careful')
  await browser.expect(403, 'POST', '/api/logout', {}, { Origin: 'https://evil.example' })
  await browser.expect(403, 'POST', '/api/logout', {}, { 'X-Nexora': '' })
  assert.equal((await browser.expect(200, 'GET', '/api/me')).user.name, 'careful')
})

test('passwords, sessions and links', async () => {
  const browser = await register('camille')
  const old = browser.cookie
  await browser.expect(403, 'POST', '/api/password', { current: 'not this one', next: 'another password' })
  await browser.expect(200, 'POST', '/api/password', { current: 'a long password', next: 'another password' })
  const thief = new Browser()
  thief.cookie = old
  assert.equal((await thief.expect(200, 'GET', '/api/me')).user, null)

  const admin = await makeAdmin('helper')
  const { users } = await admin.expect(200, 'GET', '/api/admin')
  const id = users.find((u: { name: string }) => u.name === 'camille').id
  const { link } = await admin.expect(200, 'POST', `/api/admin/users/${id}`, { action: 'reset' })
  const token = link.split('#reset=')[1]
  await thief.expect(200, 'POST', '/api/reset', { token, password: 'a third password' })
  await thief.expect(403, 'POST', '/api/reset', { token, password: 'a fourth password' })
  await thief.expect(401, 'POST', '/api/login', { login: 'camille', password: 'another password' })
  await thief.expect(200, 'POST', '/api/login', { login: 'camille@example.com', password: 'a third password' })
  clock += 31 * 24 * 3_600_000
  assert.equal((await thief.expect(200, 'GET', '/api/me')).user, null)
  const login = { login: 'helper', password: 'a long password' }
  assert.equal((await admin.expect(401, 'POST', '/api/login', login)).error, 'code')
  const code = codeOf(secrets.get('helper')!)
  await admin.expect(200, 'POST', '/api/login', { ...login, code })
  // A code seen by someone else is of no use.
  assert.equal((await new Browser().expect(401, 'POST', '/api/login', { ...login, code })).error, 'wrongCode')
  await admin.expect(403, 'POST', '/api/codes', {})

  await admin.expect(200, 'POST', `/api/admin/users/${id}`, { action: 'block' })
  await thief.expect(403, 'POST', '/api/login', { login: 'camille', password: 'a third password' })
})

test('guessing a password is slowed down', async () => {
  await register('target')
  const guess = new Browser()
  for (let i = 0; i < 10; i++) await guess.expect(401, 'POST', '/api/login', { login: 'target', password: `guess ${i}` })
  await guess.expect(429, 'POST', '/api/login', { login: 'target', password: 'a long password' })
})

test('an account deleted takes its data away', async () => {
  const browser = await register('leaving')
  await browser.submit(200, await pack(manifest('com.leaving.tool', '1.0.0'), CODE, newKey()))
  await browser.expect(200, 'POST', '/api/delete-account', { password: 'a long password' })
  const db = openDatabase(data)
  assert.equal(db.prepare("SELECT 1 FROM users WHERE name = 'leaving'").get(), undefined)
  assert.equal(db.prepare("SELECT 1 FROM submissions WHERE extension = 'com.leaving.tool'").get(), undefined)
  db.close()
})

test('a request too large is refused', async () => {
  const browser = await register('large')
  await browser.expect(413, 'POST', '/api/login', { login: 'x'.repeat(20_000), password: '' })
})
