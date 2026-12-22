// The phone link: turning it on, the address and the code to type on the phone, and the phones that may connect.
import { useEffect, useState } from 'react'
import { api, onLink, type LinkState } from '../api'

export function PhoneLink({ onClose }: { onClose: () => void }) {
  const [state, setState] = useState<LinkState | null>(null)
  const [code, setCode] = useState('')
  const [error, setError] = useState('')
  const attempt = async (f: () => Promise<LinkState>) => {
    setError('')
    try {
      setState(await f())
    } catch (e) {
      setError(String(e))
    }
  }
  useEffect(() => {
    attempt(api.linkState)
    const off = onLink(() => {
      setCode('')
      attempt(api.linkState)
    })
    return () => {
      off.then((f) => f())
    }
  }, [])
  if (!state) return null
  const problem = error || state.error
  return (
    <div className="overlay" onClick={onClose}>
      <div className="dialog" onClick={(e) => e.stopPropagation()}>
        <h3>Shannon on your phone</h3>
        <p className="hint" style={{ margin: 0 }}>
          The phone app connects to this computer over your home network, or from anywhere over a VPN such as WireGuard. Shannon answers private addresses only. A paired phone can do what
          you can do here, starting agents included.
        </p>
        <label style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
          <input type="checkbox" checked={state.enabled} onChange={(e) => (setCode(''), attempt(() => api.linkEnable(e.target.checked)))} />
          Let my phone connect
        </label>
        {state.enabled && state.listening && (
          <>
            <div className="field">
              Address to type on the phone
              {state.addresses.length === 0 && <span>No private network was found on this computer.</span>}
              {state.addresses.map((a) => (
                <span key={a.address} className="mono" style={{ color: 'var(--text)' }}>
                  {a.address}
                  {state.port === 4717 ? '' : `:${state.port}`} <span className="faint">{a.vpn ? 'VPN, works away from home' : `${a.name}, at home`}</span>
                </span>
              ))}
            </div>
            <div className="field">
              Pairing code
              {code ? (
                <span className="mono" style={{ color: 'var(--text)', fontSize: 24, letterSpacing: '.08em' }}>
                  {code}
                </span>
              ) : (
                <div>
                  <button className="btn" onClick={() => api.linkCode().then(setCode, (e) => setError(String(e)))}>
                    Show a code
                  </button>
                </div>
              )}
              {code && <span>It pairs one phone, and works for ten minutes.</span>}
            </div>
          </>
        )}
        {state.phones.length > 0 && (
          <div className="field">
            Phones that may connect
            {state.phones.map((p) => (
              <div key={p.id} style={{ display: 'flex', gap: 10, alignItems: 'center', color: 'var(--text)' }}>
                <span style={{ flex: 1 }}>
                  {p.name} <span className="faint">since {new Date(p.paired * 1000).toLocaleDateString()}</span>
                </span>
                <button className="btn small danger" onClick={() => attempt(() => api.linkForget(p.id))}>
                  Remove
                </button>
              </div>
            ))}
          </div>
        )}
        {problem && <div className="err">{problem}</div>}
        <div className="actions">
          <button className="btn primary" onClick={onClose}>
            Done
          </button>
        </div>
      </div>
    </div>
  )
}
