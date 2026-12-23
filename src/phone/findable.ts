// Keeps what appears on the screen findable for a screen reader.
//
// Android's web view remembers, for each part of the page, which parts are inside it. It forgets that when one of them
// goes away, but not when one is added (seen in Chromium 133: `mNodeInfoCache` in WebContentsAccessibilityImpl.java, and
// `OnNodeWillBeDeleted` in browser_accessibility_manager_android.cc). So once a screen reader has looked at a
// conversation, a question that appears in it can't be found, and neither can its buttons.
//
// So wherever something was added, this adds an invisible mark as well, and takes it away again a moment later.
// `dev/emulator_tour.py` fails without it.

const isMark = (n: Node) => n instanceof HTMLElement && 'mark' in n.dataset

export function keepFindable(page: Element): () => void {
  const grown = new Set<HTMLElement>()
  let soon = 0
  const mark = () => {
    soon = 0
    const marks = [...grown]
      .filter((e) => e.isConnected)
      .map((e) => {
        const m = document.createElement('span')
        m.dataset.mark = ''
        m.textContent = '…'
        e.append(m)
        return m
      })
    grown.clear()
    // Long enough for the web view to have seen it, on a slow emulator too.
    setTimeout(() => marks.forEach((m) => m.remove()), 2000)
  }
  const watch = new MutationObserver((changes) => {
    for (const c of changes) {
      if (c.target instanceof HTMLElement && !c.target.matches('select, textarea') && [...c.addedNodes].some((n) => !isMark(n))) grown.add(c.target)
    }
    // Not put off by what comes after it, so that it also works while words stream in.
    if (grown.size && !soon) soon = window.setTimeout(mark, 300)
  })
  watch.observe(page, { childList: true, subtree: true })
  return () => {
    clearTimeout(soon)
    watch.disconnect()
  }
}
