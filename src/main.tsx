import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import App from './App'
import './styles.css'

document.documentElement.dataset.palette = localStorage.getItem('palette') ?? 'signal'

async function boot() {
  // Outside Tauri (an ordinary browser, while developing), demo mode stands in for the back end.
  if (import.meta.env.DEV && !('__TAURI_INTERNALS__' in window)) {
    const { startDemo } = await import('./demo')
    startDemo()
  }
  // SHANNON_SELFTEST=1: the app drives itself through its screens and reports (selftest.ts).
  if ('__TAURI_INTERNALS__' in window && !import.meta.env.PROD) {
    const { invoke } = await import('@tauri-apps/api/core')
    if (await invoke<boolean>('selftest').catch(() => false)) {
      const { selftest } = await import('./selftest')
      // What to test with: ~/.config/shannon-v2/selftest.json ({"profile", "folder", "swarmTask"}).
      const o = await invoke<import('./selftest').SelftestOptions | null>('load_config', { name: 'selftest' }).catch(() => null)
      setTimeout(() => selftest(o ?? { profile: 'llama-cpp', folder: '/tmp', swarmTask: 'Say hello to the person.' }), 1500)
    }
  }
  createRoot(document.getElementById('root')!).render(
    <StrictMode>
      <App />
    </StrictMode>,
  )
}
boot()
