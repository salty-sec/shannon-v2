// Settings, Tools: the MCP servers that Betty uses on each computer, and the registry to add more from. Betty does the
// finding, the adding and the trying (`betty mcp`); this shows it, asks for what a server needs, and says what adding
// one means before it happens.
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { api, type ToolEntry, type ToolInput, type ToolServer, type ToolWay } from '../api'
import { machineName, type Settings } from '../settings'
import { store } from '../store'
import { openGuide, saying } from '../ui'
import { IconCheck, IconChevron, IconExternal, IconGlobe, IconPlug, IconRefresh, IconSearch, IconShield, IconTerminal, IconX } from './icons'
import { Confirm } from './Menu'
import { Going } from './Servers'
import { Segmented, Switch } from './Settings'

/** What came of trying a server. */
interface Tried {
  since?: number
  tools?: { name: string; description: string }[]
  why?: string
}
/** Kept while Settings is closed: trying one can take minutes, and goes on. */
const tried = store<Record<string, Tried>>({})
const key = (host: string, name: string) => `${host}\n${name}`

async function tryOut(host: string, name: string): Promise<Tried> {
  const put = (t: Tried) => (tried.set((all) => ({ ...all, [key(host, name)]: t })), t)
  put({ since: Date.now() })
  try {
    const t = await api.toolTry(host, name)
    return put(t.ok ? { tools: t.tools ?? [] } : { why: t.why })
  } catch (e) {
    return put({ why: String(e) })
  }
}

/** Words to begin with: the registry looks only at names, so these are words that names have. */
const IDEAS: [string, string][] = [['Web browser', 'browser'], ['Files', 'filesystem'], ['Databases', 'postgres'], ['Code', 'github'], ['Documentation', 'docs'], ['Notes', 'notes'], ['Search', 'search']]

/** Who published it: the first part of its name, which the registry has checked. */
export function publisher(name: string): string {
  const [who] = name.split('/')
  const github = /^io\.github\.(.+)$/.exec(who)
  return github ? `${github[1]} on GitHub` : who.split('.').reverse().join('.')
}
const titleOf = (e: ToolEntry) => e.title || e.name.split('/')[1] || e.name
const count = (n: number) => `${n} tool${n === 1 ? '' : 's'}`

export function Tools({ s }: { s: Settings }) {
  const [host, setHost] = useState(s.machines[0]?.host ?? '')
  const [servers, setServers] = useState<ToolServer[] | null>(null)
  const [wrong, setWrong] = useState('')
  const [open, setOpen] = useState<ToolEntry | null>(null)
  const [words, setWords] = useState('')
  const asked = useRef(0)
  const read = async () => {
    const mine = ++asked.current
    setWrong('')
    try {
      const all = await api.toolServers(host)
      if (mine === asked.current) setServers(all.servers)
    } catch (e) {
      if (mine === asked.current) setWrong(String(e))
    }
  }
  useEffect(() => {
    setServers(null)
    void read()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [host])
  const on = machineName(host)
  // The list stays behind the server they look at, where they had scrolled to.
  const list = useRef<HTMLDivElement>(null)
  const scrolled = useRef(0)
  const look = (e: ToolEntry | null) => {
    if (e) scrolled.current = list.current?.parentElement?.scrollTop ?? 0
    setOpen(e)
  }
  useLayoutEffect(() => {
    if (list.current?.parentElement) list.current.parentElement.scrollTop = open ? 0 : scrolled.current
  }, [open])

  return (
    <>
      {open && <Adding key={open.name} e={open} host={host} on={on} servers={servers ?? []} onBack={() => look(null)} onChanged={() => void read()} />}
      <div ref={list} className="tools-list" hidden={!!open}>
        <p className="set-intro">Tools from MCP servers let your agents do more: use a browser, ask a database, look something up in a service. Every agent on a computer has the ones you add there, in the swarm too, from its next conversation on. <button className="link" onClick={() => openGuide('guide', 'More tools')}>How that works</button></p>
        {s.machines.length > 1 && <Segmented label="Computer" value={host} options={s.machines.map((m) => [m.host, m.name])} onChange={setHost} />}
        {wrong && <div className="server-trouble"><pre>{wrong}</pre><button className="link" onClick={() => void read()}>Look again</button></div>}
        {servers && servers.length > 0 && <div className="label">On {on}</div>}
        {servers?.map((x) => <Added key={x.name} x={x} host={host} onChanged={() => void read()} />)}
        {!wrong && <Registry host={host} servers={servers} words={words} onWords={setWords} onOpen={look} />}
      </div>
    </>
  )
}

/** One server that is there: switch it off, try it, take it out. */
function Added({ x, host, onChanged }: { x: ToolServer; host: string; onChanged(): void }) {
  const t = tried.use()[key(host, x.name)]
  const [removing, setRemoving] = useState(false)
  const change = (how: 'on' | 'off' | 'remove') => void saying(api.toolChange(host, x.name, how).then(onChanged))
  return (
    <div className={`set-tool${x.on ? '' : ' off'}`}>
      {x.online ? <IconGlobe size={16} /> : <IconTerminal size={16} />}
      <span className="set-tool-name"><b>{x.name}</b><small title={x.runs}>{x.runs}</small></span>
      {t?.since ? <span className="server-job" role="status"><i className="spin" /> Trying <Going since={t.since} /></span> : <button className="link" aria-label={`Try ${x.name}`} title="Start it, and see which tools it has" onClick={() => void tryOut(host, x.name)}>{t?.tools ? <><IconCheck size={13} /> {count(t.tools.length)}</> : 'Try it'}</button>}
      <Switch label={`Use ${x.name}`} on={x.on} onChange={(on) => change(on ? 'on' : 'off')} />
      <button className="icon-btn" aria-label={`Remove ${x.name}`} title="Remove it" onClick={() => setRemoving(true)}><IconX size={14} /></button>
      {t?.why && <div className="server-trouble"><pre>{t.why}</pre></div>}
      {x.missing && !t?.why && <p className="set-error">The program that starts it isn’t installed there.</p>}
      {removing && <Confirm title={`Remove ${x.name}?`} action="Remove" body={<p>New conversations on {machineName(host)} won’t have its tools, and the keys you gave it are forgotten.</p>} onCancel={() => setRemoving(false)} onConfirm={() => (setRemoving(false), change('remove'))} />}
    </div>
  )
}

/** The registry: a box to search it, and what it has. */
function Registry({ host, servers, words, onWords, onOpen }: { host: string; servers: ToolServer[] | null; words: string; onWords(words: string): void; onOpen(e: ToolEntry): void }) {
  const [list, setList] = useState<ToolEntry[] | null>(null)
  const [next, setNext] = useState<string | null>(null)
  const [old, setOld] = useState(false)
  const [busy, setBusy] = useState(true)
  const [wrong, setWrong] = useState('')
  const [again, setAgain] = useState(0)
  const asked = useRef(0)
  const short = words.trim().length > 0 && !words.split(/\s+/).some((w) => w.length > 2)
  const look = async (after?: string) => {
    const mine = ++asked.current
    setBusy(true)
    setWrong('')
    try {
      const page = await api.toolSearch(host, words.trim(), after)
      if (mine !== asked.current) return
      setList((had) => (after && had ? [...had, ...page.servers.filter((e) => !had.some((h) => h.name === e.name))] : page.servers))
      setNext(page.next)
      setOld(page.old)
    } catch (e) {
      if (mine !== asked.current) return
      setWrong(String(e))
    }
    setBusy(false)
  }
  // Asked once they stop typing.
  useEffect(() => {
    if (short) {
      asked.current++
      return setBusy(false)
    }
    setBusy(true)
    const t = setTimeout(() => void look(), words ? 350 : 0)
    return () => clearTimeout(t)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [host, words, short, again])
  const added = (e: ToolEntry) => servers?.find((x) => x.from === e.name)
  return (
    <>
      <div className="label">Add from the MCP registry</div>
      <div className="tool-search">
        {busy ? <i className="spin" /> : <IconSearch size={15} />}
        <input value={words} placeholder="Search by name, such as github" aria-label="Search the registry" spellCheck={false} onChange={(e) => onWords(e.target.value)} />
        {words && <button className="icon-btn tiny" aria-label="Clear the search" onClick={() => onWords('')}><IconX size={12} /></button>}
      </div>
      <p className="tool-ideas">{IDEAS.map(([name, word]) => <button key={word} className={`btn small${words === word ? ' picked' : ''}`} onClick={() => onWords(words === word ? '' : word)}>{name}</button>)}</p>
      {old && <p className="set-error plain">The registry can’t be reached just now. This is what it said earlier.</p>}
      {wrong && <div className="server-trouble"><pre>{wrong}</pre><button className="link" onClick={() => setAgain((n) => n + 1)}><IconRefresh size={12} /> Try again</button></div>}
      {short ? <p className="none">Three letters at least.</p> : !wrong && list && !list.length && !busy ? <p className="none">No server has “{words.trim()}” in its name. The registry looks only at names, so another word may find it.</p> : null}
      {!short && !wrong && (
        <div className={`tool-list${busy ? ' stale' : ''}`}>
          {list?.map((e) => (
            <button key={e.name} className={`tool-entry${e.usable ? '' : ' no'}`} onClick={() => onOpen(e)}>
              <span className="tool-face"><IconPlug size={16} /></span>
              <span className="tool-words"><b>{titleOf(e)}</b> <small>{publisher(e.name)}</small><span>{e.description}</span></span>
              {added(e) ? <em className="on"><IconCheck size={12} /> Added</em> : !e.usable ? <em>Can’t be used</em> : e.status !== 'active' ? <em>{e.status}</em> : null}
              <IconChevron size={13} />
            </button>
          ))}
          {next && <button className="btn more" disabled={busy} onClick={() => void look(next)}>Show more</button>}
        </div>
      )}
    </>
  )
}

/** One server of the registry: what it is, what it runs, what it needs, and the button that adds it. */
function Adding({ e, host, on, servers, onBack, onChanged }: { e: ToolEntry; host: string; on: string; servers: ToolServer[]; onBack(): void; onChanged(): void }) {
  const can = e.ways.filter((w) => !w.why_not)
  const [number, setNumber] = useState((can.find((w) => !w.missing) ?? can[0])?.number)
  const way = can.find((w) => w.number === number)
  const [answers, setAnswers] = useState<Record<string, string>>({})
  const [called, setCalled] = useState(() => free(e.short, servers.map((x) => x.name)))
  const [adding, setAdding] = useState(false)
  const [wrong, setWrong] = useState('')
  const [name, setName] = useState('')
  const t = tried.use()[key(host, name)]
  const answer = (i: ToolInput) => answers[i.id] ?? (i.required || i.kind === 'switch' ? i.default : '')
  const already = servers.find((x) => x.from === e.name)
  const lacks = way?.inputs.some((i) => i.required && !answer(i).trim())
  const add = async () => {
    if (!way) return
    setAdding(true)
    setWrong('')
    try {
      const given = Object.fromEntries(way.inputs.map((i) => [i.id, answer(i)]).filter(([, v]) => v.trim()))
      const added = await api.toolAdd(host, { name: e.name, version: e.version, way: way.number, called: called.trim(), answers: given })
      setAnswers({})
      setName(added.name)
      onChanged()
      void tryOut(host, added.name)
    } catch (x) {
      setWrong(String(x))
    }
    setAdding(false)
  }
  const back = <button className="link tool-back" onClick={onBack}><IconChevron size={12} /> Back to the list</button>
  if (name)
    return (
      <div className="tool-page">
        {back}
        <h3>{t?.tools ? `${name} works` : t?.why ? `${name} is added, but doesn’t work yet` : `${name} is added`}</h3>
        {t?.since && <p className="tool-trying" role="status"><i className="spin" /> Trying it out. The first time, it is downloaded, which can take a few minutes. <Going since={t.since} /></p>}
        {t?.tools && (
          <>
            <p>New conversations on {on} have {t.tools.length ? `its ${count(t.tools.length)}` : 'it, though it has no tools of its own'}. Those that are open keep what they started with.</p>
            <ul className="tool-tools">{t.tools.map((x) => <li key={x.name}><b>{x.name.replace(/[_-]/g, ' ')}</b> {x.description}</li>)}</ul>
          </>
        )}
        {t?.why && <div className="server-trouble"><pre>{t.why}</pre></div>}
        <div className="modal-actions">
          {t?.why && <button className="btn" onClick={() => void saying(api.toolChange(host, name, 'remove').then(() => (onChanged(), onBack())))}>Remove it</button>}
          {t?.why && <button className="btn" onClick={() => void tryOut(host, name)}>Try again</button>}
          <button className="btn yes" onClick={onBack}>Done</button>
        </div>
      </div>
    )
  const link = (url: string, what: string) => url && <button className="link" title={url} onClick={() => void saying(api.openLink(url))}>{what} <IconExternal size={11} /></button>
  return (
    <form className="tool-page" onSubmit={(x) => (x.preventDefault(), way && !lacks && !adding && void add())}>
      {back}
      <h3>{titleOf(e)}</h3>
      <p>{e.description}</p>
      <p className="tool-facts"><code>{e.name}</code><span>version {e.version}</span>{link(e.repository, 'Source')}{link(e.website, 'Website')}</p>
      {e.status !== 'active' && <p className="set-error">Its publisher marked it as {e.status}. {e.status_message}</p>}
      {already && <p className="tool-already"><IconCheck size={13} /> It’s on {on} already, as {already.name}. You can add it once more, with other settings.</p>}
      {can.length > 1 && (
        <div className="tool-ways" role="radiogroup" aria-label="How to use it">
          {can.map((w) => <button key={w.number} type="button" role="radio" aria-checked={w.number === number} onClick={() => (setNumber(w.number), setAnswers({}))}><b>{w.online ? 'As a service' : `On ${on}`}</b><small>{w.online ? `at ${w.source}` : `from ${w.source}`}</small></button>)}
        </div>
      )}
      {!way && <div className="tool-care"><IconShield size={16} /><p>Betty can’t use this one. {e.ways[0]?.why_not ?? 'Its entry doesn’t say how to use it.'}</p></div>}
      {way && (
        <>
          {way.missing && <p className="set-error">It needs {way.needs}, which isn’t installed on {on}. {way.comes_with}</p>}
          {way.inputs.map((i) => <Field key={i.id} i={i} value={answer(i)} onChange={(v) => setAnswers((a) => ({ ...a, [i.id]: v }))} />)}
          <label className="tool-field"><span><b>Call it</b><small>Its tools are named after this</small></span><input className="input" value={called} maxLength={32} spellCheck={false} aria-label="Call it" onChange={(x) => setCalled(x.target.value.replace(/[^\w-]/g, '-'))} /></label>
          <Care e={e} way={way} on={on} />
        </>
      )}
      {wrong && <div className="server-trouble"><pre>{wrong}</pre></div>}
      <div className="modal-actions">
        <button type="button" className="btn" onClick={onBack}>Cancel</button>
        {way && <button className="btn yes" disabled={lacks || adding || !called.trim()}>{adding ? 'Adding…' : `Add to ${on}`}</button>}
      </div>
    </form>
  )
}

/** What adding it means, right above the button that does it. */
function Care({ e, way, on }: { e: ToolEntry; way: ToolWay; on: string }) {
  return (
    <div className="tool-care">
      <IconShield size={16} />
      <div>
        <p><b>Check it before you add it.</b> Anybody can publish in the registry, and nobody checks what a server does. This one is from <b>{publisher(e.name)}</b>. {way.online ? `Whatever an agent sends it goes to ${way.source}.` : `It runs on ${on} as you, outside the sandbox:`}</p>
        {!way.online && <pre>{way.runs}</pre>}
        {way.notes.map((n) => <p key={n}>{n}</p>)}
      </div>
    </div>
  )
}

function Field({ i, value, onChange }: { i: ToolInput; value: string; onChange(value: string): void }) {
  const hint = i.placeholder || (i.required ? '' : i.default)
  const common = { className: 'input', value, placeholder: hint, spellCheck: false, 'aria-label': i.id, autoComplete: 'off' }
  return (
    <label className="tool-field">
      <span><b>{i.id}</b>{!i.required && <i>optional</i>}{i.description && <small>{i.description}</small>}{i.secret && <small>It’s kept in a file that only you can read.</small>}</span>
      {i.choices.length ? (
        <select {...common} onChange={(e) => onChange(e.target.value)}>
          {(!i.required || !i.default) && <option value="">{i.required ? 'Choose' : i.default ? `${i.default} (usual)` : 'Leave it out'}</option>}
          {i.choices.map((c) => <option key={c} value={c}>{c}</option>)}
        </select>
      ) : i.kind === 'switch' ? (
        <Switch label={i.id} on={value === 'true'} onChange={(on) => onChange(String(on))} />
      ) : i.many ? (
        <textarea {...common} rows={2} placeholder={hint || 'One on each line'} onChange={(e) => onChange(e.target.value)} />
      ) : (
        <input {...common} type={i.secret ? 'password' : 'text'} inputMode={i.kind === 'number' ? 'decimal' : undefined} onChange={(e) => onChange(e.target.value)} />
      )}
    </label>
  )
}

/** `wanted`, or with a number when there is one already. */
function free(wanted: string, taken: string[]) {
  let name = wanted
  for (let n = 2; taken.includes(name); n++) name = `${wanted}-${n}`
  return name
}
