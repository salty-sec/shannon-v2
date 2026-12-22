// The first screen: which computer, and the code it shows.
import { useState } from 'react'
import { phone, type LinkStatus } from './link'
import { Mark } from './parts'

export function Pair({ why, onPaired }: { why: string; onPaired: (s: LinkStatus) => void }) {
  const [address, setAddress] = useState('')
  const [code, setCode] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  return (
    <form
      className="phone pair scroll"
      onSubmit={async (e) => {
        e.preventDefault()
        setBusy(true)
        setError('')
        try {
          onPaired(await phone.pair(address, code))
          history.replaceState(null, '', '#/')
        } catch (x) {
          setError(String(x))
        } finally {
          setBusy(false)
        }
      }}
    >
      <Mark size={48} />
      <h1>Shannon</h1>
      <p>Follow the agents on your computer, answer them, and get the files they make.</p>
      {why && <p className="notice bad">{why}</p>}
      <ol>
        <li>
          On your computer, open <b>Phone</b> in Shannon and turn it on.
        </li>
        <li>Away from home, turn on your VPN first.</li>
        <li>Type the address and the code it shows.</li>
      </ol>
      <label>
        Address
        <input className="field mono" value={address} onChange={(e) => setAddress(e.target.value)} placeholder="10.66.0.2" autoCapitalize="none" autoCorrect="off" autoComplete="off" spellCheck={false} inputMode="url" />
      </label>
      <label>
        Pairing code
        <input className="field mono" value={code} onChange={(e) => setCode(e.target.value.toUpperCase())} placeholder="ABCD-2345" autoCapitalize="characters" autoCorrect="off" autoComplete="off" spellCheck={false} />
      </label>
      {error && (
        <p className="notice bad" role="alert">
          {error}
        </p>
      )}
      <button className="btn primary big" disabled={busy || !address.trim() || code.replace(/[^A-Za-z0-9]/g, '').length < 8}>
        {busy ? 'Connecting…' : 'Connect'}
      </button>
    </form>
  )
}
