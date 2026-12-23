// The first screen: which computer, and the code it shows.
import { useState } from 'react'
import { Buddy } from '../components/Crew'
import { usePalette } from '../appearance'
import { phone, type LinkStatus } from './link'
import { feel } from './look'

export function Pair({ why, onPaired }: { why: string; onPaired: (s: LinkStatus) => void }) {
  const [address, setAddress] = useState('')
  const [code, setCode] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  return (
    <form
      className="page pair"
      onSubmit={async (e) => {
        e.preventDefault()
        setBusy(true)
        setError('')
        try {
          onPaired(await phone.pair(address, code))
          feel('done')
          history.replaceState(null, '', '#/')
        } catch (x) {
          setError(String(x))
        } finally {
          setBusy(false)
        }
      }}
    >
      <div className="hello">
        <span className="halo"><Buddy who="snail" mood={busy ? 'busy' : 'idle'} scale={5} hologram={usePalette() === 'cyberpunk'} /></span>
        <h1>Shannon</h1>
        <p>Follow the agents on your computer, answer them, and get the files they make.</p>
      </div>
      {why && <p className="notice error">{why}</p>}
      <section className="card">
        <ol>
          <li>On your computer, open <b>Settings, Phone</b> in Shannon and turn it on.</li>
          <li>Away from home, turn on your VPN first.</li>
          <li>Type the address and the code it shows.</li>
        </ol>
        <label>
          Address
          <input className="input mono" value={address} onChange={(e) => setAddress(e.target.value)} placeholder="10.66.0.2" autoCapitalize="none" autoCorrect="off" autoComplete="off" spellCheck={false} inputMode="url" />
        </label>
        <label>
          Pairing code
          <input className="input mono pair-code" value={code} onChange={(e) => setCode(e.target.value)} placeholder="ABCD-2345" autoCapitalize="characters" autoCorrect="off" autoComplete="off" spellCheck={false} />
        </label>
        {error && <p className="notice error" role="alert">{error}</p>}
        <button className="btn yes big" disabled={busy || !address.trim() || code.replace(/[^A-Za-z0-9]/g, '').length < 8}>
          {busy ? 'Connecting…' : 'Connect'}
        </button>
      </section>
    </form>
  )
}
