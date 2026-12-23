// A line diff for edit cards: what an edit took out and put in, with the lines it left alone as context. An Edit's
// old and new text often share most of their lines (the model quotes a block to change one word in it); shown whole,
// one red and one green, the change is lost in them.

export interface DiffLine {
  kind: 'same' | 'del' | 'add'
  text: string
  /** The part of a changed line that differs from its counterpart: [start, end) in text. */
  mark?: [number, number]
}

/** A run of unchanged lines left out of view. */
export interface DiffGap {
  kind: 'gap'
  count: number
}

/** Above this many cells (old lines x new lines) the table isn't worth building: the diff falls back to all-out, all-in. */
const MAX_CELLS = 400_000

/** The lines of `before` and `after` as a diff: kept, taken out, put in, in reading order. */
export function lineDiff(before: string, after: string): DiffLine[] {
  const a = before.split('\n')
  const b = after.split('\n')
  // Shared lines at both ends need no table.
  let head = 0
  while (head < a.length && head < b.length && a[head] === b[head]) head++
  let tail = 0
  while (tail < a.length - head && tail < b.length - head && a[a.length - 1 - tail] === b[b.length - 1 - tail]) tail++
  const same = (text: string): DiffLine => ({ kind: 'same', text })
  const middle = changed(a.slice(head, a.length - tail), b.slice(head, b.length - tail))
  return [...a.slice(0, head).map(same), ...pairUp(middle), ...a.slice(a.length - tail).map(same)]
}

/** The longest common subsequence of two lists of lines, as a diff. */
function changed(a: string[], b: string[]): DiffLine[] {
  const del = (text: string): DiffLine => ({ kind: 'del', text })
  const add = (text: string): DiffLine => ({ kind: 'add', text })
  if (!a.length || !b.length || a.length * b.length > MAX_CELLS) return [...a.map(del), ...b.map(add)]
  const w = b.length + 1
  const table = new Uint32Array((a.length + 1) * w)
  for (let i = a.length - 1; i >= 0; i--) {
    for (let j = b.length - 1; j >= 0; j--) {
      table[i * w + j] = a[i] === b[j] ? table[(i + 1) * w + j + 1] + 1 : Math.max(table[(i + 1) * w + j], table[i * w + j + 1])
    }
  }
  const out: DiffLine[] = []
  let i = 0
  let j = 0
  while (i < a.length && j < b.length) {
    if (a[i] === b[j]) {
      out.push({ kind: 'same', text: a[i] })
      i++
      j++
    } else if (table[(i + 1) * w + j] >= table[i * w + j + 1]) out.push(del(a[i++]))
    else out.push(add(b[j++]))
  }
  while (i < a.length) out.push(del(a[i++]))
  while (j < b.length) out.push(add(b[j++]))
  return out
}

/**
 * Where lines were replaced one for one (as many taken out as put in), marks what differs within each pair: the
 * part between what they share at the start and at the end. A pair with little in common gets no mark; the whole
 * line is the change.
 */
function pairUp(lines: DiffLine[]): DiffLine[] {
  const out = lines.slice()
  for (let i = 0; i < out.length; ) {
    if (out[i].kind !== 'del') {
      i++
      continue
    }
    let dels = 0
    while (out[i + dels]?.kind === 'del') dels++
    let adds = 0
    while (out[i + dels + adds]?.kind === 'add') adds++
    if (dels === adds) {
      for (let k = 0; k < dels; k++) {
        const x = out[i + k].text
        const y = out[i + dels + k].text
        let start = 0
        while (start < x.length && start < y.length && x[start] === y[start]) start++
        let end = 0
        while (end < x.length - start && end < y.length - start && x[x.length - 1 - end] === y[y.length - 1 - end]) end++
        const shared = start + end
        if (shared < 4 || shared * 2 < Math.min(x.length, y.length)) continue
        out[i + k] = { ...out[i + k], mark: [start, x.length - end] }
        out[i + dels + k] = { ...out[i + dels + k], mark: [start, y.length - end] }
      }
    }
    i += dels + adds
  }
  return out
}

/** Folds long runs of unchanged lines, keeping `context` of them next to each change. */
export function collapse(lines: DiffLine[], context = 3): (DiffLine | DiffGap)[] {
  const out: (DiffLine | DiffGap)[] = []
  for (let i = 0; i < lines.length; ) {
    if (lines[i].kind !== 'same') {
      out.push(lines[i++])
      continue
    }
    let end = i
    while (end < lines.length && lines[end].kind === 'same') end++
    const before = i === 0 ? 0 : context
    const after = end === lines.length ? 0 : context
    // Folding away a line or two saves nothing.
    if (end - i <= before + after + 2) out.push(...lines.slice(i, end))
    else out.push(...lines.slice(i, i + before), { kind: 'gap', count: end - i - before - after }, ...lines.slice(end - after, end))
    i = end
  }
  return out
}
