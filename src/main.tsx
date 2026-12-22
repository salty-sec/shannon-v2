import { StrictMode, type ComponentType } from 'react'
import { createRoot } from 'react-dom/client'

const tauri = '__TAURI_INTERNALS__' in window

async function start(): Promise<ComponentType> {
  // Outside Tauri (an ordinary browser, while developing), demo mode stands in for the back end.
  if (import.meta.env.DEV && !tauri) {
    const { startDemo } = await import('./demo')
    startDemo()
  }
  const { invoke } = await import('@tauri-apps/api/core')
  // The phone's back end (on Android, or `shannon phone-preview`) says so by knowing this command.
  if (await invoke('phone_state').then(Boolean, () => false)) {
    await import('./phone/phone.css')
    return (await import('./phone/App')).default
  }
  document.documentElement.dataset.palette = localStorage.getItem('palette') ?? 'signal'
  // SHANNON_SELFTEST=1: the app drives itself through its screens and reports (selftest.ts).
  if (tauri && !import.meta.env.PROD && (await invoke<boolean>('selftest').catch(() => false))) {
    const { selftest } = await import('./selftest')
    // What to test with: ~/.config/shannon-v2/selftest.json ({"profile", "folder", "swarmTask"}).
    const o = await invoke<import('./selftest').SelftestOptions | null>('load_config', { name: 'selftest' }).catch(() => null)
    setTimeout(() => selftest(o ?? { profile: 'llama-cpp', folder: '/tmp', swarmTask: 'Say hello to the person.' }), 1500)
  }
  await import('./styles.css')
  return (await import('./App')).default
}

start().then((App) =>
  createRoot(document.getElementById('root')!).render(
    <StrictMode>
      <App />
    </StrictMode>,
  ),
)
