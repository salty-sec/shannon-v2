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
  createRoot(document.getElementById('root')!).render(
    <StrictMode>
      <App />
    </StrictMode>,
  )
}
boot()
