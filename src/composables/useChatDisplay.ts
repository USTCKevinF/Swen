import { nextTick, onMounted, onUnmounted, shallowReactive } from 'vue'

// Read text.value inside LocalPreview so each delta updates only the active preview.
export function createAnswerBuffer(onFirstText: () => void) {
  const text = shallowReactive({ value: '' })
  let first = true
  let pending = ''
  let frame = 0
  let renderedAt = 0

  function flush() {
    if (frame) cancelAnimationFrame(frame)
    frame = 0
    if (pending) {
      text.value += pending
      pending = ''
      renderedAt = performance.now()
    }
    return text.value
  }

  function render() {
    frame = 0
    // Markdown reparses the full answer each time. Limit work for long output.
    const delay = text.value.length > 2000 ? 80 : 32
    if (performance.now() - renderedAt < delay) frame = requestAnimationFrame(render)
    else flush()
  }

  function append(delta: string) {
    pending += delta
    if (first && pending.trim()) {
      first = false
      onFirstText()
      flush()
    } else if (!frame) {
      frame = requestAnimationFrame(render)
    }
  }

  return { text, append, flush }
}

export function useChatDisplay() {
  let viewport: HTMLElement | null = null
  let observer: ResizeObserver | undefined
  let scrollFrame = 0
  let firstText: MutationObserver | undefined
  let follow = true
  let lastTop = 0

  function onScroll() {
    if (!viewport) return
    const top = viewport.scrollTop
    const gap = viewport.scrollHeight - viewport.clientHeight - top
    if (gap <= 2) follow = true
    else if (top < lastTop) follow = false
    lastTop = top
  }

  function scrollToEnd() {
    if (!viewport || !follow) return
    viewport.scrollTop = viewport.scrollHeight
    lastTop = viewport.scrollTop
  }

  // Code and formula renderers may resize more than once in a layout pass.
  // Keep scroll writes out of ResizeObserver and honor a scroll-up before paint.
  function scheduleScroll() {
    if (!follow || scrollFrame) return
    scrollFrame = requestAnimationFrame(() => {
      scrollFrame = 0
      scrollToEnd()
    })
  }

  onMounted(() => {
    viewport = document.querySelector<HTMLElement>('.option-item > .overflow-y-auto')
    if (!viewport) return
    viewport.addEventListener('scroll', onScroll, { passive: true })
    // Layout may settle after the final Markdown fragment.
    observer = new ResizeObserver(scheduleScroll)
    observer.observe(viewport)
    if (viewport.firstElementChild) observer.observe(viewport.firstElementChild)
  })

  function reset() {
    if (scrollFrame) cancelAnimationFrame(scrollFrame)
    scrollFrame = 0
    firstText?.disconnect()
    firstText = undefined
    follow = true
    lastTop = 0
  }

  onUnmounted(() => {
    reset()
    viewport?.removeEventListener('scroll', onScroll)
    observer?.disconnect()
    viewport = null
  })

  // Measure the first visible Markdown text. Mutation events can precede the
  // resize observer, so position the viewport before checking the bounds.
  function measureFirst(start: number) {
    const content = viewport?.firstElementChild
    if (!content || !window.MutationObserver) return
    firstText = new MutationObserver(() => {
      const answer = content.lastElementChild?.querySelector('.custom-md-preview')
      if (!answer?.textContent?.trim()) return
      firstText?.disconnect()
      if (!follow || !viewport) return
      scrollToEnd()
      if (document.hidden) return
      const bounds = answer.getBoundingClientRect()
      const box = viewport.getBoundingClientRect()
      if (bounds.bottom <= box.top || bounds.top >= box.bottom) return
      performance.clearMeasures('swen:visible-first')
      performance.measure('swen:visible-first', { start })
    })
    firstText.observe(content, { childList: true, subtree: true, characterData: true })
  }

  function begin(start: number) {
    reset()
    void nextTick(scrollToEnd)
    return createAnswerBuffer(() => measureFirst(start))
  }

  function focus() {
    document.querySelector<HTMLInputElement>('.option-item input')?.focus()
    scrollToEnd()
  }

  return { begin, reset, focus, scrollToEnd }
}
