import { mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'

/** `removed`: accepted once, taken back since. Its identifier stays with its author. */
export type Status = 'pending' | 'approved' | 'refused' | 'withdrawn' | 'removed'

export interface User {
  id: number
  name: string
  email: string
  password: string
  role: 'user' | 'admin'
  blocked: number
  /** Secret of the codes, once its first code was given. */
  totp: string | null
  /** Secret shown, not confirmed yet. */
  totp_new: string | null
  /** The last period used: a code serves once. */
  totp_last: number
  created_at: number
}

export interface Submission {
  id: number
  user_id: number | null
  extension: string
  version: string
  engine: string
  name_en: string
  name_fr: string
  description_en: string
  description_fr: string
  author: string
  license: string
  permissions: string
  fingerprint: string
  size: number
  sha256: string
  source: string
  note: string
  status: Status
  reason: string
  created_at: number
  decided_at: number | null
}

const SCHEMA = `
CREATE TABLE users (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL UNIQUE COLLATE NOCASE,
  email TEXT NOT NULL UNIQUE COLLATE NOCASE,
  password TEXT NOT NULL,
  role TEXT NOT NULL DEFAULT 'user' CHECK (role IN ('user', 'admin')),
  blocked INTEGER NOT NULL DEFAULT 0,
  totp TEXT,
  totp_new TEXT,
  totp_last INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL
) STRICT;
CREATE TABLE sessions (
  token TEXT PRIMARY KEY,
  user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
  expires_at INTEGER NOT NULL
) STRICT;
CREATE TABLE resets (
  token TEXT PRIMARY KEY,
  user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
  expires_at INTEGER NOT NULL
) STRICT;
CREATE TABLE submissions (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  user_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
  extension TEXT NOT NULL,
  version TEXT NOT NULL,
  engine TEXT NOT NULL,
  name_en TEXT NOT NULL,
  name_fr TEXT NOT NULL,
  description_en TEXT NOT NULL,
  description_fr TEXT NOT NULL,
  author TEXT NOT NULL,
  license TEXT NOT NULL,
  permissions TEXT NOT NULL,
  fingerprint TEXT NOT NULL,
  size INTEGER NOT NULL,
  sha256 TEXT NOT NULL,
  source TEXT NOT NULL,
  note TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'refused', 'withdrawn', 'removed')),
  reason TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  decided_at INTEGER
) STRICT;
CREATE INDEX submissions_user ON submissions (user_id);
CREATE INDEX submissions_extension ON submissions (extension, status);
CREATE TABLE events (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  at INTEGER NOT NULL,
  actor TEXT NOT NULL,
  action TEXT NOT NULL,
  target TEXT NOT NULL
) STRICT;
`

const RATINGS = `
CREATE TABLE ratings (
  extension TEXT NOT NULL,
  user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
  stars INTEGER NOT NULL CHECK (stars BETWEEN 1 AND 5),
  at INTEGER NOT NULL,
  PRIMARY KEY (extension, user_id)
) STRICT;
CREATE INDEX ratings_user ON ratings (user_id);
`

export function openDatabase(folder: string): DatabaseSync {
  mkdirSync(join(folder, 'files'), { recursive: true, mode: 0o700 })
  const db = new DatabaseSync(join(folder, 'site.db'))
  db.exec('PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000; PRAGMA secure_delete = ON')
  const { user_version } = db.prepare('PRAGMA user_version').get() as { user_version: number }
  for (const [n, change] of [SCHEMA, RATINGS].entries()) {
    if (user_version <= n) db.exec(`BEGIN; ${change} PRAGMA user_version = ${n + 1}; COMMIT`)
  }
  return db
}
