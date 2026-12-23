// Settings › Phone: the phone link. Turning it on, the address and the code to type on the phone, and the phones that
// may connect.
import { useCallback, useEffect, useState } from 'react'
import { api, onLink, type LinkState } from '../api'
import { say } from '../ui'

export function PhoneLink({ children }: { children: (state: LinkState, enable: (on: boolean) => void) => React.ReactNode }) {
  const [state, setState] = useState<LinkState | null>(null)
  const [code, setCode] = useState('')
  const attempt = useCallback((p: Promise<LinkState>) => void p.then(setState, (e) => say(String(e))), [])
  useEffect(() => {
    attempt(api.linkState())
    const off = onLink(() => {
      setCode('')
      attempt(api.linkState())
    })
    return () => void off.then((f) => f())
  }, [attempt])
  if (!state) return null
  return (
    <>
      <p className="set-intro">The phone app connects to this computer over your home network, or from anywhere over a VPN such as WireGuard. Shannon answers private addresses only. A paired phone can do what you can do here, starting agents included.</p>
      {children(state, (on) => (setCode(''), attempt(api.linkEnable(on))))}
      {state.error && <p className="set-error">{state.error}</p>}
      {state.enabled && state.listening && (
        <>
          <div className="label">Address to type on the phone</div>
          {!state.addresses.length && <p className="set-error plain">No private network was found on this computer.</p>}
          {state.addresses.map((a) => (
            <div key={a.address} className="link-address"><code>{a.address}{state.port === 4717 ? '' : `:${state.port}`}</code><small>{a.vpn ? 'VPN, works away from home' : `${a.name}, at home`}</small></div>
          ))}
          <div className="label">Pairing code</div>
          {code ? <p className="link-code"><b>{code}</b> It pairs one phone, and works for ten minutes.</p> : <button className="btn" onClick={() => void api.linkCode().then(setCode, (e) => say(String(e)))}>Show a code</button>}
        </>
      )}
      {state.phones.length > 0 && <div className="label">Phones that may connect</div>}
      {state.phones.map((p) => (
        <div key={p.id} className="link-address"><span>{p.name}</span><small>since {new Date(p.paired * 1000).toLocaleDateString()}</small><button className="btn danger" onClick={() => attempt(api.linkForget(p.id))}>Remove</button></div>
      ))}
    </>
  )
}
