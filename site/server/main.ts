/**
 * The accounts and the submissions of the site.
 *
 *     node main.ts                 serves on PORT
 *     node main.ts admin <name>    makes an account an administrator, who sets up new codes at the next sign in
 */
import { createApp } from './app.ts'
import { openDatabase } from './db.ts'

const data = process.env.DATA ?? './data'
const [command, name] = process.argv.slice(2)

if (command === 'admin' && name) {
  const db = openDatabase(data)
  const { changes } = db.prepare("UPDATE users SET role = 'admin', totp = NULL, totp_new = NULL WHERE name = ?").run(name)
  db.prepare('DELETE FROM sessions WHERE user_id = (SELECT id FROM users WHERE name = ?)').run(name)
  db.close()
  console.log(changes ? `${name} is an administrator. Sign in again.` : `No account named ${name}.`)
  process.exitCode = changes ? 0 : 1
} else if (command) {
  console.error('usage: main.ts [admin <name>]')
  process.exitCode = 2
} else {
  const port = Number(process.env.PORT ?? 4180)
  const origin = process.env.ORIGIN ?? 'http://localhost:5173'
  const server = createApp({ data, origin, catalogues: process.env.CATALOGUES?.split(' ') })
  server.listen(port, process.env.HOST ?? '127.0.0.1', () => console.log(`listening on ${port} for ${origin}`))
  for (const signal of ['SIGTERM', 'SIGINT'] as const) {
    process.once(signal, () => {
      server.close()
      server.closeIdleConnections()
    })
  }
}
