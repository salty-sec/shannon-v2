import { StrictMode, type ComponentType } from 'react'
import { createRoot } from 'react-dom/client'
import '@fontsource-variable/inter'
import '@fontsource-variable/jetbrains-mono'
import './palettes.css'

const tauri = '__TAURI_INTERNALS__' in window

async function boot(): Promise<ComponentType> {
  // Outside Tauri (an ordinary browser, while developing), demo mode stands in for the back end.
  if (import.meta.env.DEV && !tauri) {
    // `?phone` shows the phone's interface.
    if (new URLSearchParams(location.search).has('phone')) (await import('./phone/demo')).startPhoneDemo()
    else (await import('./demo')).startDemo()
  }
  const { invoke } = await import('@tauri-apps/api/core')
  // The phone's back end (on Android, or `shannon phone-preview`) says so by knowing this command.
  if (await invoke('phone_state').then(Boolean, () => false)) {
    await import('./styles.css')
    await import('./phone/phone.css')
    ;(await import('./phone/look')).startLook()
    return (await import('./phone/App')).default
  }
  // SHANNON_SELFTEST=1 (or =window, =conversation, =history, =swarm, or several with commas): the app drives itself through its
  // screens and reports (selftest.ts).
  if (tauri && !import.meta.env.PROD) {
    const parts = await invoke<string | null>('selftest').catch(() => null)
    if (parts) {
      const { selftest } = await import('./selftest')
      // What to test with: ~/.config/shannon-v2/selftest.json (SelftestOptions).
      const o = await invoke<import('./selftest').SelftestOptions | null>('load_config', { name: 'selftest' }).catch(() => null)
      setTimeout(() => selftest(o ?? { model: '', folder: '/tmp', swarmTask: 'Say hello to the person.' }, parts), 1500)
    }
  }
  const [{ startAppearance }, { loadSettings }] = await Promise.all([import('./appearance'), import('./settings'), import('./styles.css')])
  // In the kept look at once, then whatever the settings file says.
  void startAppearance()
  void loadSettings()
  return (await import('./App')).default
}

void boot().then((App) =>
  createRoot(document.getElementById('root')!).render(
    <StrictMode>
      <App />
    </StrictMode>,
  ),
)
