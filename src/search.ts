// How the command palette (Ctrl+K) ranks what you type against what it offers.

/** How well the words typed match a command: higher is better, -1 is no match. Whole words and word starts beat scattered letters. */
export function score(query: string, c: { title: string; group: string; keywords?: string }): number {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean)
  if (!words.length) return 0
  const hay = `${c.title} ${c.group} ${c.keywords ?? ''}`.toLowerCase()
  let total = 0
  for (const w of words) {
    const at = hay.indexOf(w)
    if (at >= 0) {
      total += 100 - Math.min(at, 60) + (at === 0 || hay[at - 1] === ' ' ? 30 : 0)
      continue
    }
    let from = 0
    let last = -1
    let gaps = 0
    for (const ch of w) {
      const j = hay.indexOf(ch, from)
      if (j < 0) return -1
      if (last >= 0) gaps += j - last - 1
      last = j
      from = j + 1
    }
    // Scattered letters count only when they're close together: a typo, not a coincidence.
    if (gaps > Math.max(1, Math.floor(w.length / 2))) return -1
    total += Math.max(4, 36 - gaps)
  }
  return total
}
