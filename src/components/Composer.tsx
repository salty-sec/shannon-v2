// The message box: words, pictures (attached, pasted or dropped), Betty's slash commands, and under them whatever the
// place it's in wants (the permission mode, the effort, the model...). Enter sends; Shift+Enter starts a line.
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { say } from '../ui'
import { IconPaperclip, IconSend, IconStop, IconX } from './icons'

export interface Picture {
  media_type: string
  data: string
  name: string
}

/** The longest side a picture is sent at: bigger ones cost a local model minutes to read, and it sees no more. */
const SIDE = 1568

async function read(file: File): Promise<Picture | null> {
  if (!file.type.startsWith('image/')) return null
  const img = new Image()
  const url = URL.createObjectURL(file)
  try {
    img.src = url
    await img.decode()
    const k = Math.min(1, SIDE / Math.max(img.naturalWidth, img.naturalHeight))
    const canvas = document.createElement('canvas')
    canvas.width = Math.max(1, Math.round(img.naturalWidth * k))
    canvas.height = Math.max(1, Math.round(img.naturalHeight * k))
    canvas.getContext('2d')!.drawImage(img, 0, 0, canvas.width, canvas.height)
    const type = file.type === 'image/jpeg' ? 'image/jpeg' : 'image/png'
    return { media_type: type, data: canvas.toDataURL(type, 0.9).split(',')[1], name: file.name || 'picture' }
  } catch {
    return null
  } finally {
    URL.revokeObjectURL(url)
  }
}

const COMMANDS: [string, string][] = [
  ['/compact', 'Replace the conversation so far with a summary'],
  ['/undo', 'Go back to before your last request, and put its files back'],
  ['/rewind', 'List your requests, or go back to before one of them'],
  ['/goal', 'Keep working until this is true, judged after each turn'],
  ['/jobs', 'The commands running in the background'],
  ['/notebook', "The model's working notes"],
  ['/sandbox', 'What the sandbox allows'],
  ['/tools', 'The tools the model has'],
  ['/skills', 'The skills that were found'],
  ['/context', 'How full the context is'],
]

export function Composer({ busy = false, disabled = false, placeholder, sees = false, tools, end, autoFocus, draft, onSend, onCommand, onStop }: {
  busy?: boolean
  disabled?: boolean
  placeholder: string
  /** The model sees pictures. */
  sees?: boolean
  tools?: ReactNode
  end?: ReactNode
  autoFocus?: boolean
  /** Words to start from; a new object puts them in again. */
  draft?: { text: string }
  onSend: (text: string, pictures: Picture[]) => void
  onCommand?: (text: string) => void
  onStop?: () => void
}) {
  const [text, setText] = useState('')
  const [pictures, setPictures] = useState<Picture[]>([])
  const [at, setAt] = useState(0)
  const [over, setOver] = useState(false)
  const box = useRef<HTMLTextAreaElement>(null)
  const files = useRef<HTMLInputElement>(null)

  useEffect(() => {
    if (!draft) return
    setText(draft.text)
    box.current?.focus()
  }, [draft])
  useEffect(() => {
    if (autoFocus) box.current?.focus()
  }, [autoFocus])
  useLayoutEffect(() => {
    const t = box.current
    if (!t) return
    t.style.height = 'auto'
    t.style.height = `${Math.min(t.scrollHeight, 260)}px`
  }, [text])

  const add = async (list: Iterable<File>) => {
    const all = [...list]
    if (!all.length) return
    if (!sees) return say('This model doesn’t see pictures.')
    const got = (await Promise.all(all.map(read))).filter((p) => p !== null)
    if (got.length < all.length) say('Only pictures can be attached. For other files, name the path and the model will read it.')
    setPictures((p) => [...p, ...got].slice(0, 12))
  }
  const matches = onCommand && /^\/\w*$/.test(text) ? COMMANDS.filter(([c]) => c.startsWith(text)) : []
  const chosen = matches[Math.min(at, matches.length - 1)]
  const send = () => {
    const t = text.trim()
    if (disabled || (!t && !pictures.length)) return
    if (onCommand && /^\/[a-z]+(\s|$)/.test(t)) onCommand(t)
    else onSend(t, pictures)
    setText('')
    setPictures([])
  }
  const onKey = (e: React.KeyboardEvent) => {
    if (matches.length && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
      e.preventDefault()
      return setAt((n) => (Math.min(n, matches.length - 1) + (e.key === 'ArrowDown' ? 1 : matches.length - 1)) % matches.length)
    }
    if (chosen && e.key === 'Tab') {
      e.preventDefault()
      return setText(chosen[0] + ' ')
    }
    if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
      e.preventDefault()
      if (chosen && text !== chosen[0]) return setText(chosen[0] + ' ')
      send()
    }
  }
  return (
    <div className={`composer${busy ? ' busy' : ''}${over ? ' over' : ''}`}
      onDragOver={(e) => (e.preventDefault(), setOver(true))}
      onDragLeave={() => setOver(false)}
      onDrop={(e) => (e.preventDefault(), setOver(false), void add(e.dataTransfer.files))}>
      {matches.length > 0 && (
        <ul className="slash" role="listbox">
          {matches.map(([c, what], i) => (
            <li key={c} role="option" aria-selected={c === chosen?.[0]} onPointerMove={() => setAt(i)} onClick={() => (setText(c + ' '), box.current?.focus())}>
              <code>{c}</code> {what}
            </li>
          ))}
        </ul>
      )}
      {pictures.length > 0 && (
        <div className="pictures">
          {pictures.map((p, i) => (
            <span key={i} className="picture" title={p.name}>
              <img src={`data:${p.media_type};base64,${p.data}`} alt={p.name} />
              <button aria-label={`Remove ${p.name}`} onClick={() => setPictures(pictures.filter((_, j) => j !== i))}><IconX size={10} /></button>
            </span>
          ))}
        </div>
      )}
      <textarea ref={box} rows={1} value={text} disabled={disabled} placeholder={placeholder} aria-label="Message" spellCheck
        onChange={(e) => (setText(e.target.value), setAt(0))} onKeyDown={onKey}
        onPaste={(e) => {
          const pasted = [...e.clipboardData.files]
          if (pasted.length) (e.preventDefault(), void add(pasted))
        }} />
      <div className="composer-row">
        <div className="composer-tools">
        {sees && (
          <button className="icon-btn" title="Attach pictures" aria-label="Attach pictures" onClick={() => files.current?.click()}><IconPaperclip /></button>
        )}
        <input ref={files} type="file" accept="image/*" multiple hidden onChange={(e) => (void add(e.target.files ?? []), (e.target.value = ''))} />
        {tools}
        </div>
        {end}
        {busy && onStop && <button className="send stop" title="Stop (Esc)" aria-label="Stop" onClick={onStop}><IconStop size={16} /></button>}
        {(!busy || text.trim()) && <button className="send" title={busy ? 'Send when this turn ends' : 'Send (Enter)'} aria-label="Send" disabled={disabled || (!text.trim() && !pictures.length)} onClick={send}><IconSend size={16} /></button>}
      </div>
    </div>
  )
}
