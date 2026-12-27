// Which parts of the window are open, shared by the components that show them and the ones that open them.
import { kept, store } from './store'

export type Tab = 'tasks' | 'context' | 'changes' | 'preview'

export const ui = {
  sidebar: kept('sidebar', true),
  panel: kept('panel', true),
  panelWidth: kept('panelWidth', 400),
  tab: kept<Tab>('tab', 'tasks'),
  /** A dialog over the window. */
  dialog: store<null | 'settings' | 'commands' | 'shortcuts'>(null),
  /** The section Settings opens at. */
  section: store('look'),
  /** Something that went wrong, or worked, said at the bottom of the window for a while. */
  toasts: store<{ id: number; text: string; tone: 'bad' | 'good' }[]>([]),
}

/** The guide (docs/), open at a page and a heading in it. */
export type GuidePage = 'guide' | 'servers' | 'swarm'
export const guide = store<{ page: GuidePage; section?: string } | null>(null)
export const openGuide = (page: GuidePage, section?: string) => guide.set({ page, section })

/** Escape closes the box on top, and only that one: call it with the box's backdrop. */
export function onEscape(backdrop: () => HTMLElement | null, close: () => void): () => void {
  const keys = (e: KeyboardEvent) => {
    const open = document.querySelectorAll('.modal-backdrop')
    if (e.key !== 'Escape' || e.defaultPrevented || open[open.length - 1] !== backdrop()) return
    e.preventDefault()
    close()
  }
  window.addEventListener('keydown', keys)
  return () => window.removeEventListener('keydown', keys)
}

export function openPanel(tab: Tab) {
  ui.tab.set(tab)
  ui.panel.set(true)
}
export function openSettings(section: string) {
  ui.section.set(section)
  ui.dialog.set('settings')
}

let toast = 0
export function say(text: string, tone: 'bad' | 'good' = 'bad') {
  const id = ++toast
  ui.toasts.set((t) => [...t.slice(-3), { id, text, tone }])
  setTimeout(() => dismiss(id), tone === 'bad' ? 9000 : 4000)
}
export const dismiss = (id: number) => ui.toasts.set((t) => t.filter((x) => x.id !== id))
/** For a promise nobody waits on: what goes wrong is said in a toast. */
export const saying = <T,>(p: Promise<T>): Promise<T | undefined> => p.catch((e) => void say(String(e)))
/** The same, for whoever wants to know whether it went well. */
export const wentWell = (p: Promise<unknown>): Promise<boolean> => p.then(() => true, (e) => (say(String(e)), false))
