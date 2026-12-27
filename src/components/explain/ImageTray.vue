<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'

const props = defineProps<{
  images: readonly { id: string; url: string; name: string }[]
  pending: number
  carried: boolean
  locked: boolean
  canAppend: boolean
  appendNext: boolean
  hd: boolean
  target: string
  blocked: boolean
  en: boolean
  previewUrl?: string
}>()

const emit = defineEmits<{
  remove: [id: string]
  clear: []
  toggleAppend: []
  toggleHd: []
  preview: [id: string]
}>()

const count = computed(() => {
  const n = props.images.length
  if (props.en) return props.carried ? 'Reuse ' + n : n + (n === 1 ? ' image' : ' images')
  return (props.carried ? '追问带图 · ' : '') + n + ' 张'
})

function focusInput() {
  void nextTick(() => {
    document.querySelector<HTMLInputElement>('.option-item input:not(:disabled)')?.focus({ preventScroll: true })
  })
}

function setAppend(append: boolean) {
  if (append !== props.appendNext) emit('toggleAppend')
  focusInput()
}

const dialog = ref<HTMLDialogElement>()
const previewId = ref('')
const index = computed(() => props.images.findIndex(image => image.id === previewId.value))
const current = computed(() => props.images[index.value])
const zoomed = ref(false)

function preview(id: string) {
  previewId.value = id
  zoomed.value = false
  emit('preview', id)
  if (!id) {
    dialog.value?.close()
    focusInput()
    return
  }
  void nextTick(() => {
    if (current.value && !dialog.value?.open) dialog.value?.showModal()
  })
}

function step(delta: number) {
  const n = props.images.length
  if (n > 1) preview(props.images[(index.value + delta + n) % n].id)
}

watch(current, image => {
  if (!image && previewId.value) preview('')
})
</script>

<template>
  <section v-if="images.length || pending" class="image-tray" :aria-label="en ? 'Attachments' : '图片附件'">
    <div class="tray-line">
      <span aria-live="polite">{{ pending ? (en ? 'Preparing…' : '处理中…') : count }}</span>
      <span class="destination" :class="{ blocked }" :title="target">
        {{ blocked ? '⚠ ' : '→ ' }}{{ target }}
      </span>
      <button type="button" class="hd" :aria-pressed="hd" :disabled="locked"
        :title="en ? 'High resolution for small text' : '高清发送，适合小字截图'"
        @click="emit('toggleHd'); focusInput()">{{ en ? 'HD' : '高清' }}</button>
      <button type="button" :disabled="locked && !pending" @click="emit('clear'); focusInput()">
        {{ en ? 'Clear' : '清空' }}
      </button>
    </div>
    <div v-if="images.length" class="tray-line">
      <div v-for="(image, i) in images" :key="image.id" class="thumb">
        <button type="button" class="open" :aria-label="(en ? 'Preview image ' : '预览图片 ') + (i + 1)"
          :title="image.name" @click="preview(image.id)">
          <img :src="image.url" alt="" draggable="false">
          <span>{{ i + 1 }}</span>
        </button>
        <button type="button" class="remove" :disabled="locked"
          :aria-label="(en ? 'Remove image ' : '移除图片 ') + (i + 1)"
          @click="emit('remove', image.id); focusInput()">×</button>
      </div>
      <div v-if="carried" class="paste-mode">
        <span>{{ en ? 'Next paste' : '下次粘贴' }}</span>
        <div class="choices">
          <button type="button" :aria-pressed="!appendNext" :disabled="locked"
            @click="setAppend(false)">{{ en ? 'Replace' : '替换' }}</button>
          <button type="button" :aria-pressed="appendNext" :disabled="locked || !canAppend"
            @click="setAppend(true)">{{ en ? 'Add' : '追加' }}</button>
        </div>
      </div>
    </div>

    <Teleport to="body">
      <dialog v-if="current" ref="dialog" class="image-preview"
        :aria-label="en ? 'Image preview' : '图片预览'"
        @cancel.prevent="preview('')" @keydown.esc.stop.prevent="preview('')"
        @keydown.left.stop.prevent="step(-1)" @keydown.right.stop.prevent="step(1)">
        <div class="preview-controls">
          <span class="filename">{{ current.name }}</span>
          <template v-if="images.length > 1">
            <button type="button" :aria-label="en ? 'Previous' : '上一张'" @click="step(-1)">‹</button>
            <span aria-live="polite">{{ index + 1 }} / {{ images.length }}</span>
            <button type="button" :aria-label="en ? 'Next' : '下一张'" @click="step(1)">›</button>
          </template>
          <button type="button" autofocus :aria-label="en ? 'Close' : '关闭'" @click="preview('')">×</button>
        </div>
        <div :key="current.id" class="canvas" :class="{ zoomed }" @click.self="preview('')">
          <img :src="previewUrl || current.url" :alt="current.name" draggable="false" @click="zoomed = !zoomed">
        </div>
      </dialog>
    </Teleport>
  </section>
</template>

<style scoped>
.image-tray {
  flex: none;
  margin-top: 4px;
  padding: 4px 9px 7px;
  border: 1px solid #e5e7eb;
  background: #fff;
  border-radius: 9px;
  color: #525d70;
  font-size: 12px;
  line-height: 18px;
  white-space: nowrap;
}
.tray-line, .preview-controls, .choices {
  display: flex;
  align-items: center;
  gap: 6px;
}
.tray-line + .tray-line { margin-top: 6px; gap: 9px; }
.destination, .filename {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.destination { color: #717b8d; }
.blocked { color: #a15b17; }
button { border-radius: 5px; padding: 1px 5px; }
button:enabled:hover { background-color: #f0f2f6; }
button:disabled { opacity: .5; cursor: default; }
button:focus-visible { outline: 2px solid #85a5cf; outline-offset: 1px; }
.hd { background: #f4f5f7; }
.hd[aria-pressed="true"] { color: #2b5990; background: #dfeefe; }
.thumb { position: relative; width: 44px; min-width: 30px; }
.open {
  display: block;
  width: 100%;
  height: 42px;
  padding: 0;
  border-radius: 7px;
  background: #f3f4f6;
  overflow: hidden;
  cursor: zoom-in;
}
.open img { width: 100%; height: 100%; object-fit: cover; }
.open span, .remove {
  position: absolute;
  color: white;
  background: rgb(35 43 55 / 72%);
  text-align: center;
}
.open span { bottom: 2px; left: 2px; width: 15px; line-height: 15px; border-radius: 5px; font-size: 10px; }
.remove {
  top: -4px;
  right: -4px;
  width: 18px;
  height: 18px;
  padding: 0;
  font-size: 15px;
  line-height: 15px;
  border: 1px solid white;
  border-radius: 50%;
}
.remove:enabled:hover { background: #333e50; }
.paste-mode { margin-left: auto; color: #697589; font-size: 11px; text-align: center; }
.choices { gap: 0; padding: 2px; background: #f1f3f6; border-radius: 7px; }
.choices button[aria-pressed="true"] { color: #334155; background: #fff; box-shadow: 0 1px 3px #2332481c; }
.image-preview {
  position: fixed;
  inset: 0;
  width: 100%;
  height: 100%;
  max-width: none;
  max-height: none;
  margin: 0;
  padding: 0 8px 8px;
  border: 0;
  border-radius: 10px;
  background: #232731;
  color: #fff;
  font-size: 12px;
}
.image-preview[open] { display: flex; flex-direction: column; }
.preview-controls { height: 38px; gap: 8px; padding-left: 5px; }
.preview-controls button { width: 28px; line-height: 24px; font-size: 20px; }
.preview-controls button:hover { background: #ffffff26; }
.canvas { flex: 1; display: flex; overflow: auto; }
.canvas img { margin: auto; max-width: 100%; max-height: 100%; cursor: zoom-in; }
.zoomed img { flex: none; max-width: none; max-height: none; cursor: zoom-out; }
</style>
