// Numbers, times and names as people read them.

/** A token count, short: 2,412 is 2.4K; a power-of-two window such as 131,072 is 128K. */
export const kTokens = (n: number) => {
  if (n >= 4096 && n % 1024 === 0) return `${n / 1024}K`
  return n >= 1000 ? `${(n / 1000).toFixed(n >= 100_000 ? 0 : 1)}K` : String(n)
}

export function duration(ms: number): string {
  if (ms < 1000) return `${Math.round(ms)} ms`
  const s = ms / 1000
  if (s < 60) return `${s.toFixed(s < 10 ? 1 : 0)} s`
  if (s < 3600) return `${Math.floor(s / 60)} min ${Math.round(s % 60)} s`
  return `${Math.floor(s / 3600)} h ${Math.round((s % 3600) / 60)} min`
}

/** A clock for something under way: 0:07, 12:40, 1:02:09. */
export function clock(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000))
  const two = (n: number) => String(n).padStart(2, '0')
  return s < 3600 ? `${Math.floor(s / 60)}:${two(s % 60)}` : `${Math.floor(s / 3600)}:${two(Math.floor((s % 3600) / 60))}:${two(s % 60)}`
}

/** How long ago (ms since the epoch), in a word or two. */
export function ago(time: number): string {
  const s = (Date.now() - time) / 1000
  if (s < 45) return 'just now'
  if (s < 3600) return `${Math.max(1, Math.round(s / 60))} min ago`
  if (s < 86400) return `${Math.floor(s / 3600)} h ago`
  if (s < 86400 * 7) return `${Math.floor(s / 86400)} d ago`
  return new Date(time).toLocaleDateString(undefined, { month: 'short', day: 'numeric' })
}

export const basename = (path: string) => path.replace(/\/+$/, '').split('/').pop() || path

/** A path as shown: from the project's folder when it's inside it, else with `~` for the home folder. */
export function shortPath(path: string, cwd?: string): string {
  if (cwd && path.startsWith(cwd.replace(/\/+$/, '') + '/')) return path.slice(cwd.replace(/\/+$/, '').length + 1)
  return path.replace(/^\/(?:home|Users)\/[^/]+/, '~')
}

/** The first line of what was said, as a title. */
export function titleOf(text: string): string {
  const line = (text.split('\n').find((l) => l.trim()) ?? text).replace(/[`*_#>]/g, '').replace(/\s+/g, ' ').trim()
  return line.length > 64 ? `${line.slice(0, 61).replace(/\s+\S*$/, '')}…` : line
}

export const plural = (n: number, one: string, many = one + 's') => `${n.toLocaleString()} ${n === 1 ? one : many}`

/** A file's size, as in "861 KB". */
export const fileSize = (n: number) => (n < 1000 ? plural(n, 'byte') : n < 999_500 ? `${Math.round(n / 1000)} KB` : `${(n / 1e6).toFixed(1).replace(/\.0$/, '')} MB`)

/** Pictures, sound and films, which are shown or played rather than read. */
export const MEDIA = /\.(png|jpe?g|gif|webp|avif|bmp|ico|wav|mp3|ogg|opus|flac|m4a|mp4|webm)$/i
export const SOUND = /\.(wav|mp3|ogg|opus|flac|m4a)$/i
/** What the preview can show. */
export const PREVIEWABLE = /\.(html?|svg|png|jpe?g|gif|webp|pdf)$/i
