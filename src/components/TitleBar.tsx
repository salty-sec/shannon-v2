// The window's own title bar: one slim strip that moves the window (double-click fills the screen), with the way to
// everything (Ctrl+K) in the middle and the window's buttons at the end. The system's title bar is switched off
// (tauri.conf.json), so the window's edges are handled here too.
import { useEffect, useState } from 'react'
import { ui } from '../ui'
import { IconSearch, IconSidebar, Logo, WinClose, WinMaximize, WinMinimize, WinRestore } from './icons'

const inApp = '__TAURI_INTERNALS__' in window
const win = async () => (await import('@tauri-apps/api/window')).getCurrentWindow()

export function TitleBar({ onClose }: { onClose: () => void }) {
  const [filled, setFilled] = useState(false)
  useEffect(() => {
    // appearance.ts notes on the root whether the window fills the screen.
    const root = document.documentElement
    const read = () => setFilled(root.dataset.window === 'maximized')
    const o = new MutationObserver(read)
    o.observe(root, { attributes: true, attributeFilter: ['data-window'] })
    read()
    return () => o.disconnect()
  }, [])
  const open = ui.sidebar.use()
  return (
    <header className="titlebar" data-tauri-drag-region>
      <div className="tb-side" data-tauri-drag-region>
        <button className="icon-btn" title={`${open ? 'Hide' : 'Show'} the sidebar (Ctrl+B)`} aria-label="Sidebar" onClick={() => ui.sidebar.set(!open)}>
          <IconSidebar />
        </button>
        <span className="brand" data-tauri-drag-region>
          <Logo size={18} /> <span className="brand-name" data-tauri-drag-region>Shannon</span>
        </span>
      </div>
      <button className="tb-search" onClick={() => ui.dialog.set('commands')} title="Find a conversation or a command (Ctrl+K)">
        <IconSearch size={13} /> <span>Search or run a command</span> <kbd>Ctrl K</kbd>
      </button>
      <div className="tb-side end" data-tauri-drag-region>
        <button className="win-btn" aria-label="Minimize" title="Minimize" onClick={async () => inApp && (await win()).minimize()}>
          <WinMinimize />
        </button>
        <button className="win-btn" aria-label={filled ? 'Restore' : 'Maximize'} title={filled ? 'Restore' : 'Maximize'} onClick={async () => inApp && (await win()).toggleMaximize()}>
          {filled ? <WinRestore /> : <WinMaximize />}
        </button>
        <button className="win-btn close" aria-label="Close" title="Close" onClick={onClose}>
          <WinClose />
        </button>
      </div>
    </header>
  )
}

const EDGES = ['North', 'South', 'East', 'West', 'NorthEast', 'NorthWest', 'SouthEast', 'SouthWest'] as const
/** Thin strips along the window's edges, to resize it by (hidden when it fills the screen). */
export function Edges() {
  if (!inApp) return null
  return (
    <>
      {EDGES.map((e) => (
        <div key={e} className={`edge ${e}`} onPointerDown={async (ev) => ev.button === 0 && (await win()).startResizeDragging(e)} />
      ))}
    </>
  )
}
