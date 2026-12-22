// How full a model's context is: a ring, as big as the place wants.
import { kTokens } from '../format'

/** Past two thirds it warms, past 85% it's nearly time to compact. */
export const heat = (used: number, max: number) => (max > 0 && used / max >= 0.85 ? 'hot' : max > 0 && used / max >= 0.65 ? 'warm' : '')

export function Ring({ used, max, size = 18, width = 2.5, children }: { used: number; max: number; size?: number; width?: number; children?: React.ReactNode }) {
  const p = max > 0 ? Math.min(1, used / max) : 0
  const r = (size - width) / 2
  const around = 2 * Math.PI * r
  return (
    <span className={`ring ${heat(used, max)}`} style={{ width: size, height: size }} title={max ? `${used.toLocaleString()} of ${max.toLocaleString()} tokens in the context` : `${used.toLocaleString()} tokens in the context`}>
      <svg width={size} height={size} viewBox={`0 0 ${size} ${size}`} aria-hidden="true">
        <circle className="track" cx={size / 2} cy={size / 2} r={r} fill="none" strokeWidth={width} />
        {used > 0 && <circle className="fill" cx={size / 2} cy={size / 2} r={r} fill="none" strokeWidth={width} strokeLinecap="round" strokeDasharray={around} strokeDashoffset={around * (1 - Math.max(p, 0.012))} />}
      </svg>
      {children && <span className="ring-in">{children}</span>}
    </span>
  )
}

export const ofMax = (used: number, max: number) => `${kTokens(used)}${max ? ` / ${kTokens(max)}` : ''}`
export const percent = (used: number, max: number) => (max > 0 ? `${Math.round((used / max) * 100)}%` : '')
