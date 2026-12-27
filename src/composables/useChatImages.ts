import { computed, onUnmounted, ref, shallowRef, type Ref } from 'vue'
import { ElMessage } from 'element-plus'
import { clipboardImages, MAX_IMAGES, prepareImage, type Attachment } from '../utils/images'

export function useChatImages(loading: Ref<boolean>, en: Ref<boolean>) {
  const images = shallowRef<Attachment[]>([])
  const queued = ref(0)
  const converting = ref(false)
  const pending = computed(() => queued.value + Number(converting.value))
  const carried = ref(false)
  const hd = ref(false)
  const appendNext = ref(false)
  const previewId = ref('')
  const previewUrl = computed(() => images.value.find(i => i.id === previewId.value)?.full)
  const canAppend = computed(() => carried.value && images.value.length < MAX_IMAGES)
  const locked = computed(() => loading.value || !!pending.value)
  let generation = 0
  let failures = 0
  let queue = Promise.resolve()

  function clear() {
    generation++
    queue = Promise.resolve()
    queued.value = 0
    converting.value = false
    images.value = []
    previewId.value = ''
    carried.value = appendNext.value = hd.value = false
  }
  onUnmounted(clear)

  function remove(id: string) {
    if (locked.value) return
    images.value = images.value.filter(img => img.id !== id)
    if (!images.value.length) clear()
  }

  // Keep input order even for back-to-back pastes. Commit each batch atomically.
  function prepare(files: File[], reencode = false) {
    const current = generation
    if (reencode) converting.value = true
    else queued.value += files.length
    queue = queue.then(async () => {
      const batch: Attachment[] = []
      const quality = reencode ? !hd.value : hd.value
      const replace = reencode || (carried.value && !appendNext.value)
      try {
        for (const file of files) {
          if (current !== generation) return
          const id = reencode ? images.value[batch.length].id : crypto.randomUUID()
          batch.push(await prepareImage(file, quality, id))
        }
        if (current !== generation) return
        images.value = replace ? batch : [...images.value, ...batch]
        hd.value = quality
        if (!reencode) carried.value = appendNext.value = false
      } catch {
        if (current !== generation) return
        failures++
        ElMessage.warning(en.value
          ? 'Images unchanged. Try PNG or JPEG up to 20 MB and 40 MP each.'
          : '图片未更改。请试试 PNG 或 JPEG，单张不超过 20 MB 和 4000 万像素。')
      } finally {
        if (current === generation) {
          if (reencode) converting.value = false
          else queued.value -= files.length
        }
      }
    })
  }

  function pasteImages(event: ClipboardEvent) {
    const files = clipboardImages(event.clipboardData)
    if (!files.length) return
    event.preventDefault()
    if (loading.value || previewId.value) return
    const replace = carried.value && !appendNext.value
    const total = (replace ? 0 : images.value.length) + queued.value + files.length
    if (total > MAX_IMAGES) {
      failures++
      ElMessage.warning(en.value ? 'Up to 4 images. This paste was skipped.' : '每组最多 4 张，本次粘贴未加入。')
      return
    }
    prepare(files)
  }

  // Enter immediately after paste must not race decoding or send a partial group.
  async function ready() {
    const task = queue
    const errors = failures
    await task
    return queue === task && failures === errors && !pending.value
  }

  function toggleHd() {
    if (locked.value || !images.value.length) return
    prepare(images.value.map(i => i.file), true)
  }

  return { images, pending, carried, hd, canAppend, appendNext, previewId, previewUrl,
    locked, pasteImages, clear, remove, toggleHd, ready }
}
