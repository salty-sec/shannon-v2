// How full a model's context is: a ring (in the header) or a bar (on a swarm agent's card).
import { kTokens } from '../state'

const tone = (p: number) => (p >= 0.85 ? ' hot' : p >= 0.65 ? ' warm' : '')

export function Ring({ used, max }: { used: number; max: number }) {
  const p = max > 0 ? Math.min(1, used / max) : 0
  const r = 8
  const c = 2 * Math.PI * r
  return (
    <span className={'gauge' + tone(p)} title={max ? `${used.toLocaleString()} of ${max.toLocaleString()} tokens in the context` : `${used.toLocaleString()} tokens`}>
      <svg width="20" height="20" viewBox="0 0 20 20">
        <circle className="track" cx="10" cy="10" r={r} fill="none" strokeWidth="3" />
        <circle className="fill" cx="10" cy="10" r={r} fill="none" strokeWidth="3" strokeLinecap="round" strokeDasharray={c} strokeDashoffset={c * (1 - p)} />
      </svg>
      {kTokens(used)}
      {max ? ` / ${kTokens(max)}` : ''}
    </span>
  )
}

export function Bar({ used, max }: { used: number; max: number }) {
  const p = max > 0 ? Math.min(1, used / max) : 0
  return (
    <div>
      <div className={'ctxbar' + tone(p)}>
        <div style={{ width: `${Math.max(p * 100, used ? 2 : 0)}%` }} />
      </div>
      <div className="ctxline">
        <span>context</span>
        <span>
          {kTokens(used)}
          {max ? ` / ${kTokens(max)} · ${Math.round(p * 100)}%` : ''}
        </span>
      </div>
    </div>
  )
}
