// The message box, as on the desktop, for a thumb: it grows with what is typed, and its button sends, or stops the
// model when there is nothing to send.
import { useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { IconSend, IconStop } from '../components/icons'
import { feel } from './look'

export function Composer({ placeholder, busy, disabled, draft, onSend, onStop, children }: {
  placeholder: string
  busy?: boolean
  disabled?: boolean
  /** Words to put in the box. */
  draft?: { text: string }
  /** Answering false (later, too) puts the words back: they weren't taken. */
  onSend: (text: string) => void | Promise<boolean>
  onStop?: () => void
  children?: ReactNode
}) {
  const [text, setText] = useState('')
  const [sent, setSent] = useState(0)
  const box = useRef<HTMLTextAreaElement>(null)
  useLayoutEffect(() => {
    if (draft) setText(draft.text)
  }, [draft])
  useLayoutEffect(() => {
    const t = box.current!
    t.style.height = 'auto'
    t.style.height = Math.min(t.scrollHeight, 168) + 'px'
  }, [text])
  const stop = busy && onStop && !text.trim()
  return (
    <div className="composer">
      <textarea ref={box} rows={1} aria-label={placeholder} placeholder={placeholder} disabled={disabled} value={text} onChange={(e) => setText(e.target.value)} />
      <div className="composer-row">
        <div className="composer-tools">{children}</div>
        {stop ? (
          <button className="send stop" aria-label="Stop" onClick={() => (feel('done'), onStop())}>
            <IconStop size={18} />
          </button>
        ) : (
          <button
            key={sent}
            className={`send${sent ? ' sent' : ''}`}
            aria-label="Send"
            disabled={disabled || !text.trim()}
            onClick={() => {
              feel('done')
              const t = text.trim()
              void onSend(t)?.then((taken) => taken || setText((now) => now || t))
              setText('')
              setSent((n) => n + 1)
            }}
          >
            <IconSend size={18} />
          </button>
        )}
      </div>
    </div>
  )
}
