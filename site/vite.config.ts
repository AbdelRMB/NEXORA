import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

// The site shares its host with the updates: the manifest is at /beta.json.
const updates = { '/beta.json': { target: 'https://updatenexora.abdelrahimriche.com', changeOrigin: true } }

export default defineConfig({
  plugins: [react(), tailwindcss()],
  build: { license: { fileName: 'licenses.md' } },
  server: { proxy: updates },
  preview: { proxy: updates },
})
