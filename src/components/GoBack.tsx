// Going back to before one of the person's requests: what that would do to the files, before it is done. Betty works it
// out (/rewind --look); a file that the person changed is left alone, and this says which.
import { useEffect, useRef, useState } from 'react'
import { plural } from '../format'
import type { Plan } from '../state'
import { onEscape } from '../ui'
import { PutList } from './Transcript'

export function GoBack({ text, requests, plan, onGo, onCancel }: {
  text: string
  /** How many requests go, this one included. */
  requests: number
  /** Undefined until Betty has answered. */
  plan: Plan | undefined
  /** files: put them back too. */
  onGo: (files: boolean) => void
  onCancel: () => void
}) {
  const back = useRef<HTMLDivElement>(null)
  const [slow, setSlow] = useState(false)
  useEffect(() => onEscape(() => back.current, onCancel), [onCancel])
  useEffect(() => {
    if (plan) return
    const t = setTimeout(() => setSlow(true), 15_000)
    return () => clearTimeout(t)
  }, [plan])
  const files = plan?.files?.length ?? 0
  const ready = !!plan && !plan.error
  return (
    <div ref={back} className="modal-backdrop" onPointerDown={(e) => e.target === e.currentTarget && onCancel()}>
      <div className="modal go-back" role="alertdialog" aria-modal="true" aria-label="Go back to before this?">
        <h3>Go back to before this?</h3>
        <blockquote>{text}</blockquote>
        <div className="modal-body">
          {!plan && !slow && <p><i className="spin" /> Looking at what changed since…</p>}
          {!plan && slow && <p>Betty hasn’t answered. The one on that computer may be too old for this: build the newest one, the way you installed it.</p>}
          {plan?.error && <p>{plan.error}</p>}
          {ready && (
            <>
              <p>{requests === 1 ? 'This request' : `This request and the ${requests === 2 ? 'one' : requests - 1} after it`} and all that came of {requests === 1 ? 'it' : 'them'} leave the conversation. The words come back to the message box.</p>
              {!files && !plan.left?.length && <p>No files changed since then.</p>}
              <PutList {...plan} />
            </>
          )}
        </div>
        <div className="modal-actions">
          <button className="btn" autoFocus onClick={onCancel}>{plan?.error || slow ? 'Close' : 'Cancel'}</button>
          {ready && files > 0 && <button className="btn" title="The files stay as they are now" onClick={() => onGo(false)}>Only the conversation</button>}
          {!plan?.error && !(slow && !plan) && <button className="btn yes" disabled={!ready} onClick={() => onGo(true)}>{files ? `Go back, with ${plural(files, 'file')}` : 'Go back'}</button>}
        </div>
      </div>
    </div>
  )
}
