// What an edit changed, line by line, and a conversation's changes gathered by file.
import type { Item } from '../state'

export type Line = [kind: ' ' | '+' | '-', text: string]

/** The lines two texts share, and the ones only one of them has (the usual longest-common-subsequence diff). */
export function diff(before: string, after: string): Line[] {
  const a = before === '' ? [] : before.split('\n')
  const b = after === '' ? [] : after.split('\n')
  // Past this the table is too big to be worth it on a phone: all of one, then all of the other.
  if (a.length * b.length > 400_000) return [...a.map((l): Line => ['-', l]), ...b.map((l): Line => ['+', l])]
  const w = b.length + 1
  const len = new Uint32Array((a.length + 1) * w)
  for (let i = a.length - 1; i >= 0; i--)
    for (let j = b.length - 1; j >= 0; j--) len[i * w + j] = a[i] === b[j] ? len[(i + 1) * w + j + 1] + 1 : Math.max(len[(i + 1) * w + j], len[i * w + j + 1])
  const out: Line[] = []
  let i = 0
  let j = 0
  while (i < a.length || j < b.length) {
    if (i < a.length && j < b.length && a[i] === b[j]) {
      out.push([' ', a[i++]])
      j++
    } else if (i < a.length && (j === b.length || len[(i + 1) * w + j] >= len[i * w + j + 1])) out.push(['-', a[i++]])
    else out.push(['+', b[j++]])
  }
  return out
}

type ToolItem = Extract<Item, { kind: 'tool' }>

export const isEdit = (t: ToolItem) => /(^|_)edit$/.test(t.name) && !!t.args && typeof t.args === 'object'
export const isWrite = (t: ToolItem) => /(^|_)write$/.test(t.name) && !!t.args && typeof t.args === 'object'
export const changesFile = (t: ToolItem) => isEdit(t) || isWrite(t)

const known = new WeakMap<object, Line[]>()

/** The lines a write or an edit changes. A write replaces a file whose old text isn't in the event, so all of it is new. */
export function lines(t: ToolItem): Line[] {
  let l = known.get(t.args)
  if (!l) {
    l = isWrite(t) ? diff('', String(t.args.content ?? '').replace(/\n$/, '')) : diff(String(t.args.old_text ?? ''), String(t.args.new_text ?? ''))
    known.set(t.args, l)
  }
  return l
}

export const count = (l: Line[], kind: '+' | '-') => l.reduce((n, [k]) => n + (k === kind ? 1 : 0), 0)

export interface FileChange {
  path: string
  written: boolean
  hunks: Line[][]
  added: number
  removed: number
}

/** Every file a conversation changed, in the order it first touched them. */
export function changes(items: Item[]): FileChange[] {
  const by = new Map<string, FileChange>()
  for (const it of items) {
    if (it.kind !== 'tool' || it.status !== 'done' || !changesFile(it)) continue
    const path = String(it.args.path ?? '')
    const l = lines(it)
    let f = by.get(path)
    if (!f || isWrite(it)) {
      f = { path, written: isWrite(it), hunks: [], added: 0, removed: 0 }
      by.set(path, f)
    }
    f.hunks.push(l)
    f.added += count(l, '+')
    f.removed += count(l, '-')
  }
  return [...by.values()]
}
