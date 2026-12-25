import { createHash, randomBytes, scrypt, timingSafeEqual } from 'node:crypto'

const COST = { N: 2 ** 16, r: 8, p: 1, maxmem: 128 * 1024 * 1024 }

/** Each hash takes 64 MB: one after the other. */
let queue: Promise<unknown> = Promise.resolve()

function derive(password: string, salt: Buffer): Promise<Buffer> {
  const work = () =>
    new Promise<Buffer>((done, fail) => {
      scrypt(password.normalize('NFKC'), salt, 32, COST, (e, key) => (e ? fail(e) : done(key)))
    })
  const next = queue.then(work, work)
  queue = next
  return next
}

export async function hashPassword(password: string): Promise<string> {
  const salt = randomBytes(16)
  return `${salt.toString('hex')}:${(await derive(password, salt)).toString('hex')}`
}

const nobody = `${'00'.repeat(16)}:${'00'.repeat(32)}`

/** Takes as long for an account that does not exist. */
export async function checkPassword(password: string, stored: string | undefined): Promise<boolean> {
  const [salt, hash] = (stored ?? nobody).split(':').map((h) => Buffer.from(h, 'hex'))
  return timingSafeEqual(await derive(password, salt), hash) && stored !== undefined
}

export const newToken = () => randomBytes(32).toString('base64url')
/** What the database keeps of a token: a copy of it opens nothing. */
export const hashToken = (token: string) => createHash('sha256').update(token).digest('hex')
