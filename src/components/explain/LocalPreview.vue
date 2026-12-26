<template>
  <MdPreview :key="features" :model-value="modelValue"
    :no-highlight="!(features & CODE)" :no-katex="!(features & MATH)"
    :no-mermaid="!(features & DIAGRAM)" />
</template>

<script lang="ts">
import { config, MdPreview } from 'md-editor-v3'
import mermaidUrl from 'mermaid/dist/mermaid.min.js?url'

// The editor checks its extensions on mount. Keep plain answers independent of
// the three renderers and share a single lazy import across streaming previews.
const CODE = 1, MATH = 2, DIAGRAM = 4
config({ editorExtensions: { mermaid: { js: mermaidUrl } } })
const loaders = {
  [CODE]: () => Promise.all([import('highlight.js/lib/common'),
    import('highlight.js/styles/atom-one-light.css')]).then(([code]) => {
    config({ editorExtensions: { highlight: { instance: code.default } } })
  }),
  [MATH]: () => Promise.all([import('katex'), import('katex/dist/katex.min.css')]).then(([math]) => {
    config({ editorExtensions: { katex: { instance: math.default } } })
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
import { ref, watch } from 'vue'
const props = defineProps<{ modelValue: string }>()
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
watch(() => props.modelValue, text => {
  if (!(requested & MATH) && text.includes('$')) enable(MATH)
  if (!(requested & CODE) && /(?:```|~~~)/.test(text)) enable(CODE)
  if (!(features.value & DIAGRAM) && /(?:```|~~~)\s*mermaid\b/i.test(text)) {
    features.value |= DIAGRAM
  }
}, { immediate: true })
</script>
