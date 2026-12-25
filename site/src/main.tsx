import '@fontsource-variable/archivo/wdth.css'
import '@fontsource-variable/inter'
import '@fontsource-variable/jetbrains-mono'
import './index.css'

import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'

/** Each page brings its own code. */
async function page() {
  switch (location.pathname.split('/')[1]) {
    case 'account':
      return (await import('./pages/Account')).Account
    case 'admin':
      return (await import('./pages/Admin')).Admin
    case 'developers':
      return (await import('./pages/Developers')).Developers
    default:
      return (await import('./App')).App
  }
}

void page().then((Page) =>
  createRoot(document.getElementById('root')!).render(
    <StrictMode>
      <Page />
    </StrictMode>,
  ),
)
