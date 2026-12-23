// A value the whole interface shares: components that `use` it draw again when it changes.
import { useSyncExternalStore } from 'react'

export interface Store<T> {
  get(): T
  set(next: T | ((now: T) => T)): void
  use(): T
  on(heard: () => void): () => void
}

export function store<T>(initial: T): Store<T> {
  let value = initial
  const listeners = new Set<() => void>()
  const on = (heard: () => void) => {
    listeners.add(heard)
    return () => void listeners.delete(heard)
  }
  const get = () => value
  return {
    get,
    set(next) {
      const now = typeof next === 'function' ? (next as (now: T) => T)(value) : next
      if (Object.is(now, value)) return
      value = now
      listeners.forEach((heard) => heard())
    },
    use: () => useSyncExternalStore(on, get),
    on,
  }
}

/** A choice about the window itself (which panes are open, how wide), kept in the window's own storage. */
export function kept<T>(key: string, fallback: T): Store<T> {
  let first = fallback
  try {
    const v = localStorage.getItem(`shannon.${key}`)
    if (v !== null) first = JSON.parse(v) as T
  } catch {
    // Storage unavailable, or something unreadable in it: the fallback.
  }
  const s = store<T>(first)
  s.on(() => {
    try {
      localStorage.setItem(`shannon.${key}`, JSON.stringify(s.get()))
    } catch {
      // It lasts until the window closes.
    }
  })
  return s
}
