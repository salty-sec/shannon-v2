// What the agents made for the person: files they sent, and the ones on the swarm's board.
import { useEffect, useState, type Dispatch, type SetStateAction } from 'react'
import { home, onDownload, phone } from './link'
import { IconChevron, IconExternal, IconFile } from '../components/icons'
import { highlight } from '../markdown'
import { IconDown } from './icons'
import { Bar, ago, bytes } from './parts'
import type { Known } from './useHome'

/** Files saved to Downloads since the app opened, by id. */
export type Saves = Record<string, { uri?: string; error?: string; busy?: boolean }>

export function SaveButtons({ id, name, saves, setSaves, get }: { id: string; name: string; saves: Saves; setSaves: Dispatch<SetStateAction<Saves>>; get: (save: (sent: string) => Promise<string>) => Promise<string> }) {
  const s = saves[id]
  const set = (v: Saves[string]) => setSaves((x) => ({ ...x, [id]: v }))
  if (s?.uri)
    return (
      <>
        <button className="btn" onClick={() => phone.open(s.uri!, name).catch((e) => set({ uri: s.uri, error: String(e) }))}>
          Open
        </button>
        <button className="btn" onClick={() => phone.open(s.uri!, name, true).catch((e) => set({ uri: s.uri, error: String(e) }))}>
          <IconExternal size={15} /> Share
        </button>
        <span className={s.error ? 'bad' : 'good'} role="status">
          {s.error ?? 'Saved to Downloads'}
        </span>
      </>
    )
  return (
    <>
      <button
        className="btn yes"
        disabled={s?.busy}
        onClick={async () => {
          set({ busy: true })
          try {
            set({ uri: await get((sent) => phone.save(sent, name)) })
          } catch (e) {
            set({ error: String(e) })
          }
        }}
      >
        <IconDown size={16} /> {s?.busy ? 'Saving…' : 'Save'}
      </button>
      {s?.error && (
        <span className="bad" role="alert">
          {s.error}
        </span>
      )}
    </>
  )
}

export function Files({ known, saves, setSaves, forget }: { known: Known; saves: Saves; setSaves: Dispatch<SetStateAction<Saves>>; forget: (id: string) => void }) {
  const [text, setText] = useState<Record<string, string>>({})
  const [got, setGot] = useState<Record<string, number>>({})
  useEffect(() => {
    const off = onDownload((d) => d.of && setGot((g) => ({ ...g, [d.id]: Math.round((100 * d.got) / d.of!) })))
    return () => {
      off.then((f) => f())
    }
  }, [])
  const board = Object.values(known.swarm.files).sort((a, b) => b.ts - a.ts)
  const nothing = known.loaded && known.files.length === 0 && board.length === 0
  return (
    <>
      <Bar title="Files" sub={known.files.length ? 'What your agents sent you' : undefined} />
      <main className="page cards">
        {known.files.map((f, i) => (
          <section className="card file" key={f.id} style={{ '--i': i } as React.CSSProperties}>
            <div className="file-head">
              <span className="badge"><IconFile size={18} /></span>
              <span className="grow">
                <code>{f.name}</code>
                <small>{f.from} · {bytes(f.size)} · {ago(f.ts)}</small>
              </span>
            </div>
            {f.note && <p>{f.note}</p>}
            {saves[f.id]?.busy && <span className="bar-thin"><i style={{ width: `${got[f.id] ?? 4}%` }} /></span>}
            <div className="ask-row">
              <SaveButtons id={f.id} name={f.name} saves={saves} setSaves={setSaves} get={(save) => save(f.id)} />
              {!saves[f.id]?.busy && (
                <button className="btn quiet" aria-label={`Remove ${f.name} from this list`} onClick={() => forget(f.id)}>
                  Remove
                </button>
              )}
            </div>
          </section>
        ))}
        {board.length > 0 && <div className="label">On the swarm’s board</div>}
        {board.map((f, i) => {
          const id = `board:${f.name}:${f.ts}`
          const open = id in text
          const sent = `board/${f.name.split('/').map(encodeURIComponent).join('/')}`
          return (
            <section className="card file" key={f.name} style={{ '--i': known.files.length + i } as React.CSSProperties}>
              <button
                className={`file-head${open ? ' open' : ''}`}
                aria-expanded={open}
                onClick={async () => {
                  if (open) return setText(({ [id]: _, ...rest }) => rest)
                  const t = !f.text ? '' : await home.swarmFile(f.name).catch((e) => String(e))
                  setText((x) => ({ ...x, [id]: t }))
                }}
              >
                <span className="badge"><IconFile size={18} /></span>
                <span className="grow">
                  <code>{f.name}</code>
                  <small>{known.swarm.agents[f.by]?.called || f.by} · {bytes(f.size)} · {ago(f.ts)}</small>
                </span>
                <IconChevron size={14} className="chev" />
              </button>
              {open && (
                <>
                  {f.text ? <pre className="out" dangerouslySetInnerHTML={{ __html: highlight(text[id].slice(0, 40_000), f.name) }} /> : <p>This isn’t text. Save it, and your phone can open it.</p>}
                  {saves[id]?.busy && <span className="bar-thin"><i style={{ width: `${got[sent] ?? 4}%` }} /></span>}
                  <div className="ask-row">
                    <SaveButtons id={id} name={f.name} saves={saves} setSaves={setSaves} get={() => phone.save(sent, f.name.split('/').pop()!)} />
                  </div>
                </>
              )}
            </section>
          )
        })}
        {nothing && (
          <div className="none">
            <IconFile size={40} />
            <b>No files yet</b>When an agent finishes something you asked for, it can send it here. Ask for it: “send me the report when it’s done”.
          </div>
        )}
      </main>
    </>
  )
}
