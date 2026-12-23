// The guide, inside Shannon: the same pages as docs/ in the repository, so there is one text to keep right.
import { useEffect, useRef } from 'react'
import guideText from '../../docs/guide.md?raw'
import servers from '../../docs/servers.md?raw'
import swarm from '../../docs/swarm.md?raw'
import { api } from '../api'
import { guide, onEscape, openGuide, saying, type GuidePage } from '../ui'
import { IconComputer, IconNote, IconSwarm, IconX } from './icons'
import { Markdown } from './Transcript'

const REPOSITORY = 'https://github.com/salty-sec/shannon-v2'
const PAGES: Record<GuidePage, { name: string; text: string; icon: typeof IconX }> = {
  guide: { name: 'Using Shannon', text: guideText, icon: IconNote },
  servers: { name: 'Model servers', text: servers, icon: IconComputer },
  swarm: { name: 'Swarms', text: swarm, icon: IconSwarm },
}
/** Pictures are for GitHub: here the app itself is right behind the page. */
const words = (text: string) => text.replace(/^!\[.*\n+/gm, '')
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
  // From one page to another, or to a part of one (GitHub's anchors: small letters, with dashes between). The
  // repository's other pages open there. Links to anywhere else open in the browser, as they do in a reply.
  const follow = (e: React.MouseEvent) => {
    const href = (e.target as Element).closest('a')?.getAttribute('href')
    if (!href || /^\w+:/.test(href)) return
    e.preventDefault()
    e.stopPropagation()
    const [file, anchor] = href.split('#')
    const page = file ? file.replace(/\.md$/, '') : at.page
    if (!(page in PAGES)) return void saying(api.openLink(new URL(file, `${REPOSITORY}/blob/main/docs/`).href))
    openGuide(page as GuidePage, anchor && sections(PAGES[page as GuidePage].text).find((s) => s.toLowerCase().replace(/[^\w -]/g, '').replace(/ /g, '-') === anchor))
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
          <div ref={page} className="guide-page" onClickCapture={follow}><Markdown text={words(PAGES[at.page].text)} /></div>
        </section>
      </div>
    </div>
  )
}
