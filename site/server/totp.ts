/** The codes of authenticator applications (RFC 6238): six digits, thirty seconds. */
import { createHmac, randomBytes, timingSafeEqual } from 'node:crypto'

const LETTERS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'
const PERIOD = 30_000

/** 160 random bits, in base 32. */
export const newSecret = () => Array.from(randomBytes(32), (b) => LETTERS[b % 32]).join('')

function decode(secret: string): Buffer {
  const bits = [...secret].map((c) => LETTERS.indexOf(c).toString(2).padStart(5, '0')).join('')
  return Buffer.from(bits.match(/.{8}/g)!.map((b) => Number.parseInt(b, 2)))
}

export function codeAt(secret: string, period: number): string {
  const counter = Buffer.alloc(8)
  counter.writeBigUInt64BE(BigInt(period))
  const mac = createHmac('sha1', decode(secret)).update(counter).digest()
  const number = mac.readUInt32BE(mac[19] & 15) & 0x7fffffff
  return String(number % 1_000_000).padStart(6, '0')
}

/** The period of `code`, if it is that of now or the one before or after: clocks differ a little. */
export function checkCode(secret: string, code: string, now: number): number | undefined {
  if (!/^\d{6}$/.test(code)) return undefined
  const current = Math.floor(now / PERIOD)
  return [current - 1, current, current + 1].find((p) => timingSafeEqual(Buffer.from(codeAt(secret, p)), Buffer.from(code)))
}
