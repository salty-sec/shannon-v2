// A box that keeps to its end while it grows (a reply being written, the message board), until the person scrolls up in
// it. From then on it stays where they are, however fast it grows, until they come back to the end.
import { useLayoutEffect, useRef, useState, type UIEvent, type WheelEvent } from 'react'

/** This close to the end, about three lines, counts as being there for someone scrolling down to it. */
const NEAR = 64

export function useFollow() {
  const box = useRef<HTMLDivElement>(null)
  const following = useRef(true)
  /** Where the box was and where its end was when last looked at, to tell a person's scroll from the box growing. */
  const last = useRef({ at: 0, end: 0 })
  const wheeledUp = useRef(0)
  const [away, setAway] = useState(false)
  const follow = (on: boolean) => {
    following.current = on
    setAway(!on)
  }
  const look = (b: HTMLElement) => {
    const at = b.scrollTop
    const end = b.scrollHeight - b.clientHeight
    const moved = at - last.current.at
    // The event of an earlier jump to the end can arrive just after the wheel began to turn.
    const turning = performance.now() - wheeledUp.current < 300
    // Up, and not because the box got shorter: the person did that, whatever with (keys, the scroll bar, a finger).
    if (following.current && moved < -1 && end - at > 2) follow(false)
    // Down to the end, or to what was the end a moment ago, before more arrived.
    else if (!following.current && !turning && (end - at <= 2 || (moved > 0 && at >= last.current.end - NEAR))) follow(true)
    last.current = { at, end }
  }
  // After every change, since any of them can make the box taller.
  useLayoutEffect(() => {
    const b = box.current
    if (!b) return
    look(b)
    if (following.current) {
      b.scrollTop = b.scrollHeight
      last.current.at = b.scrollTop
    }
  })
  return {
    box,
    /** Whether the person has scrolled away from the end. */
    away,
    toEnd: () => {
      follow(true)
      if (box.current) box.current.scrollTop = box.current.scrollHeight
    },
    on: {
      onScroll: (e: UIEvent<HTMLElement>) => look(e.currentTarget),
      // The wheel is heard before anything has moved, so the next word that arrives doesn't undo its first step.
      onWheel: (e: WheelEvent<HTMLElement>) => {
        const b = e.currentTarget
        if (e.deltaY < 0 && b.scrollHeight > b.clientHeight) {
          wheeledUp.current = performance.now()
          follow(false)
        } else if (e.deltaY > 0 && b.scrollTop + e.deltaY * (e.deltaMode ? 16 : 1) >= b.scrollHeight - b.clientHeight - 2) {
          // This turn of the wheel reaches the end; by the time it gets there, more may have arrived.
          wheeledUp.current = 0
          follow(true)
        } else if (e.deltaY > 0 && !following.current) {
          // Still on the way down in here: a box around this one has nothing to follow yet.
          e.stopPropagation()
        }
      },
    },
  }
}
