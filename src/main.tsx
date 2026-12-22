import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import '@fontsource-variable/inter'
import '@fontsource-variable/jetbrains-mono'
import App from './App'
import { startAppearance } from './appearance'
import { loadSettings } from './settings'
import './palettes.css'
import './styles.css'

async function boot() {
  // Outside Tauri (an ordinary browser, while developing), demo mode stands in for the back end.
  if (import.meta.env.DEV && !('__TAURI_INTERNALS__' in window)) {
    const { startDemo } = await import('./demo')
    startDemo()
  }
  // SHANNON_SELFTEST=1 (or =window, =conversation, =history, =swarm, or several with commas): the app drives itself through its
  // screens and reports (selftest.ts).
  if ('__TAURI_INTERNALS__' in window && !import.meta.env.PROD) {
    const { invoke } = await import('@tauri-apps/api/core')
    const parts = await invoke<string | null>('selftest').catch(() => null)
    if (parts) {
      const { selftest } = await import('./selftest')
      // What to test with: ~/.config/shannon-v2/selftest.json (SelftestOptions).
      const o = await invoke<import('./selftest').SelftestOptions | null>('load_config', { name: 'selftest' }).catch(() => null)
      setTimeout(() => selftest(o ?? { model: '', folder: '/tmp', swarmTask: 'Say hello to the person.' }, parts), 1500)
    }
  }
  // In the kept look at once, then whatever the settings file says.
  void startAppearance()
  void loadSettings()
  createRoot(document.getElementById('root')!).render(
    <StrictMode>
      <App />
    </StrictMode>,
  )
}
boot()
