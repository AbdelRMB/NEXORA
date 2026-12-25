import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'

import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { defineConfig, type Plugin } from 'vite'

// The site shares its host with the updates: the manifests are at /latest.json and /beta.json.
const server = { target: 'https://updatenexora.abdelrahimriche.com', changeOrigin: true }
const updates = { '/latest.json': server, '/beta.json': server, '/api': { target: 'http://127.0.0.1:4180' } }

/** The other pages, at their own address: the server only gives files that exist. */
const pages: Plugin = {
  name: 'pages',
  apply: 'build',
  closeBundle() {
    const page = readFileSync('dist/index.html', 'utf8')
    for (const [name, title] of [['account', 'Compte'], ['admin', 'Administration'], ['developers', 'Écrire une extension']]) {
      mkdirSync(`dist/${name}`, { recursive: true })
      const robots = name === 'developers' ? '' : '<meta name="robots" content="noindex" />'
      writeFileSync(`dist/${name}/index.html`, page.replace(/<title>.*<\/title>/, `${robots}<title>${title} · NEXORA</title>`))
    }
  },
}

export default defineConfig({
  plugins: [react(), tailwindcss(), pages],
  build: { license: { fileName: 'licenses.md' } },
  server: { proxy: updates },
  preview: { proxy: updates },
})
