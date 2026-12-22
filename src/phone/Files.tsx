// What the agents made for the person: files they sent, and the ones on the swarm's board.
import { useEffect, useState, type Dispatch, type SetStateAction } from 'react'
import { home, onDownload, phone } from './link'
import { Empty, Icon, Top, ago, bytes } from './parts'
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
          <Icon name="share" /> Share
        </button>
        <span className={s.error ? 'bad small' : 'hint'} role="status">
          {s.error ?? 'Saved to Downloads'}
        </span>
      </>
    )
  return (
    <>
      <button
        className="btn"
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
        <Icon name="down" /> {s?.busy ? 'Saving…' : 'Save'}
      </button>
      {s?.error && (
        <span className="bad small" role="alert">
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
  return (
    <>
      <Top title="Files" />
      <main className="scroll cards">
        {known.files.map((f) => (
          <section className="panel file" key={f.id}>
            <div className="row">
              <span className="badge quiet">
                <Icon name="file" />
              </span>
              <span className="grow">
                <span className="mono wrap">{f.name}</span>
                <span className="dim small">
                  {f.from} · {bytes(f.size)} · {ago(f.ts)}
                </span>
              </span>
            </div>
            {f.note && <p>{f.note}</p>}
            <div className="choices pad">
              <SaveButtons id={f.id} name={f.name} saves={saves} setSaves={setSaves} get={(save) => save(f.id)} />
              {saves[f.id]?.busy && got[f.id] != null && <span className="hint">{got[f.id]}%</span>}
              {!saves[f.id]?.busy && (
                <button className="btn ghost" aria-label={`Remove ${f.name} from this list`} onClick={() => forget(f.id)}>
                  Remove
                </button>
              )}
            </div>
          </section>
        ))}
        {board.length > 0 && <h2 className="section">On the swarm's board</h2>}
        {board.map((f) => {
          const id = `board:${f.name}:${f.ts}`
          return (
            <section className="panel file" key={f.name}>
              <button
                className="row"
                aria-expanded={id in text}
                onClick={async () => {
                  if (id in text) setText(({ [id]: _, ...rest }) => rest)
                  else {
                    const t = await home.swarmFile(f.name).catch((e) => String(e))
                    setText((x) => ({ ...x, [id]: t }))
                  }
                }}
              >
                <span className="badge quiet">
                  <Icon name="file" />
                </span>
                <span className="grow">
                  <span className="mono wrap">{f.name}</span>
                  <span className="dim small">
                    {f.by} · {bytes(f.size)} · {ago(f.ts)}
                  </span>
                </span>
                <Icon name="chevron" size={14} />
              </button>
              {id in text && (
                <>
                  <pre className="out">{text[id].slice(0, 40_000)}</pre>
                  <div className="choices pad">
                    <SaveButtons id={id} name={f.name} saves={saves} setSaves={setSaves} get={async () => phone.saveText(f.name, await home.swarmFile(f.name))} />
                  </div>
                </>
              )}
            </section>
          )
        })}
        {known.loaded && known.files.length === 0 && board.length === 0 && (
          <Empty title="No files yet">
            <p>When an agent finishes something you asked for, it can send it here. Ask for it: “send me the report when it's done”.</p>
          </Empty>
        )}
      </main>
    </>
  )
}
