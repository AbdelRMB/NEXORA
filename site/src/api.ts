export interface Me {
  name: string
  email: string
  role: 'user' | 'admin'
  /** An administrator without codes yet. */
  setup: boolean
}
export interface Submission {
  id: number
  extension: string
  version: string
  engine: string
  name_en: string
  name_fr: string
  description_en: string
  description_fr: string
  author: string
  license: string
  permissions: string[]
  fingerprint: string
  size: number
  source: string
  note: string
  status: 'pending' | 'approved' | 'refused' | 'withdrawn' | 'removed'
  reason: string
  created_at: number
  /** In the catalogue the application reads. */
  online: boolean
  user?: string | null
}
export interface Account {
  id: number
  name: string
  email: string
  role: 'user' | 'admin'
  blocked: number
  created_at: number
  submissions: number
}
export interface Overview {
  submissions: Submission[]
  users: Account[]
  events: { at: number; actor: string; action: string; target: string }[]
}

/** A refusal of the server: a code, translated by the page. */
export class ApiError extends Error {
  code: string
  detail: string
  constructor(code: string, detail = '') {
    super(code)
    this.code = code
    this.detail = detail
  }
}

async function call<T>(method: string, path: string, body?: BodyInit): Promise<T> {
  let answer: Response
  try {
    answer = await fetch(`/api/${path}`, { method, body, headers: method === 'GET' ? {} : { 'X-Nexora': '1' } })
  } catch {
    throw new ApiError('offline')
  }
  const value = await answer.json().catch(() => ({ error: 'offline' }))
  if (!answer.ok) throw new ApiError(value.error, value.detail)
  return value as T
}

export const get = <T>(path: string) => call<T>('GET', path)
export const post = <T = unknown>(path: string, body: object = {}) => call<T>('POST', path, JSON.stringify(body))

/** The length of the form, the form, the file. */
export function submit(file: Uint8Array<ArrayBuffer>, form: { french: string; source: string; note: string }) {
  const text = new TextEncoder().encode(JSON.stringify(form))
  const length = new DataView(new ArrayBuffer(4))
  length.setUint32(0, text.length, true)
  return call<{ id: number }>('POST', 'submissions', new Blob([length, text, file]))
}
