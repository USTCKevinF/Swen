<template>
  <MdPreview v-if="prime || text" :key="features" :model-value="text"
    :no-highlight="!(features & CODE)" :no-katex="!(features & MATH)"
    :no-mermaid="!(features & DIAGRAM)" />
</template>

<script lang="ts">
import { config, MdPreview } from 'md-editor-v3'
import { previewCache } from '../../utils/preview-cache'
import type { KatexOptions } from 'katex'
import type { HighlightOptions } from 'highlight.js'
import mermaidUrl from 'mermaid/dist/mermaid.min.js?url'

// The editor checks its extensions on mount. Keep plain answers independent of
// the three renderers and share a single lazy import across streaming previews.
const CODE = 1, MATH = 2, DIAGRAM = 4
config({ editorExtensions: { mermaid: { js: mermaidUrl } } })
// md-editor-v3 calls these methods for every block on every update.
// Keep the original options and use a separate key for auto-detection.
const blocks = previewCache()
let initialized = false
const loaders = {
  [CODE]: () => Promise.all([import('highlight.js/lib/common'),
    import('highlight.js/styles/atom-one-light.css')]).then(([code]) => {
    const hl = code.default
    const instance = {
      getLanguage: hl.getLanguage,
      highlight(source: string, options: HighlightOptions) {
        const value = blocks.render('code', JSON.stringify(options), source,
          () => hl.highlight(source, options).value)
        return { value }
      },
      highlightAuto(source: string) {
        const value = blocks.render('auto', '', source, () => hl.highlightAuto(source).value)
        return { value }
      }
    }
    config({ editorExtensions: { highlight: { instance } } })
  }),
  [MATH]: () => Promise.all([import('katex'), import('katex/dist/katex.min.css')]).then(([math]) => {
    const instance = {
      renderToString(source: string, options: KatexOptions) {
        return blocks.render('math', JSON.stringify(options), source,
          () => math.default.renderToString(source, options))
      }
    }
    config({ editorExtensions: { katex: { instance } } })
  })
}
let ready = 0
const loading = new Map<number, Promise<void>>()
function load(feature: keyof typeof loaders) {
  let pending = loading.get(feature)
  if (!pending) {
    pending = loaders[feature]().then(() => { ready |= feature })
    loading.set(feature, pending)
  }
  return pending
}
</script>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
const props = defineProps<{ modelValue: string | { value: string } }>()
// Initialize the renderer while the first network request is in flight.
// Later answers mount with their first text already available, avoiding
// the editor's deferred update for an initially empty preview.
const prime = !initialized
onMounted(() => { initialized = true })
const text = computed(() => typeof props.modelValue === 'string'
  ? props.modelValue : props.modelValue.value)
// The final preview can reuse blocks from the stream during the hand-off.
// Drop their cache when the streaming preview or a conversation is removed.
onUnmounted(() => blocks.clear())
const features = ref(0)
let requested = 0
function enable(feature: keyof typeof loaders) {
  requested |= feature
  if (ready & feature) {
    features.value |= feature
    return
  }
  load(feature).then(() => { features.value |= feature }).catch(() => {
    // Keep the original Markdown readable if a packaged asset cannot load.
    loading.delete(feature)
  })
}
watch(text, text => {
  if (!(requested & MATH) && text.includes('$')) enable(MATH)
  if (!(requested & CODE) && /(?:```|~~~)/.test(text)) enable(CODE)
  if (!(features.value & DIAGRAM) && /(?:```|~~~)\s*mermaid\b/i.test(text)) {
    features.value |= DIAGRAM
  }
}, { immediate: true })
</script>
