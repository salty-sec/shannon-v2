// The guide, inside Shannon: the same pages as docs/ in the repository, so there is one text to keep right.
import { useEffect, useRef } from 'react'
import servers from '../../docs/servers.md?raw'
import swarm from '../../docs/swarm.md?raw'
import { guide, onEscape, openGuide, type GuidePage } from '../ui'
import { IconComputer, IconSwarm, IconX } from './icons'
import { Markdown } from './Transcript'

const PAGES: Record<GuidePage, { name: string; text: string; icon: typeof IconX }> = {
  servers: { name: 'Model servers', text: servers, icon: IconComputer },
  swarm: { name: 'Swarms', text: swarm, icon: IconSwarm },
}
const sections = (text: string) => [...text.matchAll(/^## (.+)$/gm)].map((m) => m[1])

export function Guide() {
  const at = guide.use()
  const back = useRef<HTMLDivElement>(null)
  const page = useRef<HTMLDivElement>(null)
  const close = () => guide.set(null)
  useEffect(() => onEscape(() => back.current, close), [])
  useEffect(() => {
    const heading = at?.section && [...(page.current?.querySelectorAll('h2, h3') ?? [])].find((h) => h.textContent === at.section)
    if (heading) heading.scrollIntoView({ block: 'start' })
    else if (page.current) page.current.scrollTop = 0
  }, [at])
  if (!at) return null
  // From one page to the other. Links to anywhere else open in the browser, as they do in a reply.
  const follow = (e: React.MouseEvent) => {
    const to = (e.target as Element).closest('a')?.getAttribute('href')?.match(/^(\w+)\.md/)?.[1]
    if (!to || !(to in PAGES)) return
    e.preventDefault()
    e.stopPropagation()
    openGuide(to as GuidePage)
  }
  return (
    <div ref={back} className="modal-backdrop" onPointerDown={(e) => e.target === e.currentTarget && close()}>
      <div className="modal settings guide" role="dialog" aria-modal="true" aria-label="Guide">
        <nav aria-label="The guide’s pages">
          <h3>Guide</h3>
          {(Object.keys(PAGES) as GuidePage[]).map((id) => {
            const { name, text, icon: Icon } = PAGES[id]
            return (
              <div key={id}>
                <button className={`side-item${at.page === id && !at.section ? ' on' : ''}`} onClick={() => openGuide(id)}><Icon size={15} /> <span className="side-text">{name}</span></button>
                {at.page === id && sections(text).map((s) => <button key={s} className={`guide-part${at.section === s ? ' on' : ''}`} onClick={() => openGuide(id, s)}>{s}</button>)}
              </div>
            )
          })}
        </nav>
        <section>
          <header><span className="grow" /><button className="icon-btn" aria-label="Close" onClick={close}><IconX size={14} /></button></header>
          <div ref={page} className="guide-page" onClickCapture={follow}><Markdown text={PAGES[at.page].text} /></div>
        </section>
      </div>
    </div>
  )
}
