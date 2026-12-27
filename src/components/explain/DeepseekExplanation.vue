<template>
  <div class="option-item flex flex-col h-full">
    <!-- 聊天历史区域 -->
    <div class="flex-1 overflow-y-auto">
      <div class="flex flex-col gap-2">
        <!-- 对话历史 -->
        <template v-for="(item, index) in chatHistory" :key="index">
          <!-- 用户问题 -->
          <div class="text-[13px] pl-3 bg-gray-100 rounded-lg h-10 flex items-center text-gray-500 overflow-hidden hover:cursor-pointer relative group" @click="copyQuestion(item.question)">
            <div class="overflow-hidden text-ellipsis whitespace-nowrap">
              {{"Q: " + item.question }}
            </div>
            <div class="absolute right-2 top-1/2 transform -translate-y-1/2 bg-white/80 px-2 py-0.5 rounded text-xs opacity-0 group-hover:opacity-100 transition-opacity">
              {{ t('explain.copyQuestion') }}
            </div>
          </div>
          <!-- AI回答 -->
          <div v-if="item.answer" class="flex flex-col selectable-text bg-gray-100 p-3 rounded-lg mb-4">
            <MdPreview 
              :modelValue="item.answer"
              :preview-theme="'default'"
              class="custom-md-preview"
            />
            <div class="flex justify-start mt-1 hover:cursor-pointer">
              <el-tooltip
                :content="t('explain.copyAnswer')"
                placement="top"
                effect="light"
              >
                <el-button 
                  type="info" 
                  size="small" 
                  link
                  @click="copyAnswer(item.answer)"
                >
                  <img src="/logo/copydocument.svg" class="w-4 h-4 " />
                </el-button>
              </el-tooltip>
            </div>
          </div>
        </template>

        <!-- 当前回答（如果正在加载） -->
        <div v-if="isLoading" class="flex flex-col selectable-text bg-gray-100 p-3 rounded-lg mb-4">
          <MdPreview 
            :modelValue="deepseekResponse"
            :preview-theme="'default'"
            class="custom-md-preview"
          />
        </div>
      </div>
    </div>

    <!-- 输入框区域 - 固定在底部 -->
    <ImageTray v-if="images.length || pending"
      :images="images" :pending="pending" :carried="carried" :locked="locked"
      :can-append="canAppend" :append-next="appendNext" :hd="hd"
      :target="target" :blocked="blocked" :en="en" :preview-url="previewUrl"
      @remove="remove" @clear="clear" @toggle-append="appendNext = !appendNext"
      @toggle-hd="toggleHd" @preview="previewId = $event"
    />
    <div class="flex gap-2 sticky bottom-0 py-1" @paste.capture="pasteImages">
      <el-input
        v-model="newQuestion"
        :placeholder="isLoading ? t('explain.answering') : t('explain.continueAsking')"
        :disabled="isLoading"
        @keydown.enter="handleKeyDown"
        autofocus="true"
      />
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, inject, ref, watch, type ShallowRef } from 'vue'
import { ElMessage } from 'element-plus'
import { useI18n } from 'vue-i18n'
import ImageTray from './ImageTray.vue'
import { useChatImages } from '../../composables/useChatImages'
import MdPreview from './LocalPreview.vue'
import 'md-editor-v3/lib/preview.css'
import type { Config, Message } from '../../utils/chat'
import { useChatSession } from '../../composables/useChatSession'

const { t, locale } = useI18n()
const props = defineProps<{ messages: Message[] }>()
const config = inject<ShallowRef<Config | null>>('chat-config')!
const { chatHistory, isLoading, deepseekResponse, ask, reset, focus } = useChatSession(config, locale)
const newQuestion = ref('')

const en = computed(() => locale.value === 'en')
const { images, pending, carried, hd, appendNext, canAppend, previewId, previewUrl, locked,
  pasteImages, clear, remove, toggleHd, ready } = useChatImages(isLoading, en)
const blocked = computed(() => config.value?.vision !== true)
const target = computed(() => {
  if (!config.value) return en.value ? 'Loading…' : '读取设置中…'
  if (!blocked.value) return config.value.target
  return en.value ? 'Choose an image model' : '请切换到看图模型'
})

async function handleKeyDown(e: KeyboardEvent) {
  if (e.isComposing || e.keyCode === 229 || isLoading.value || previewId.value) return
  const draft = newQuestion.value
  if (pending.value) {
    const destination = config.value
    if (!await ready() || config.value !== destination || draft !== newQuestion.value ||
      previewId.value || isLoading.value || document.hidden || !document.hasFocus()) return
  }
  const group = images.value
  const text = draft.trim()
  if (!text && (!group.length || carried.value)) return
  if (!config.value) {
    ElMessage.info('正在读取设置')
    return
  }
  if (!group.length) {
    newQuestion.value = ''
    void ask(text, 'chat')
    return
  }
  if (blocked.value) {
    ElMessage.warning(en.value ? 'Choose an image model or enable image input in model settings.'
      : '请切换到看图模型，或在「选择模型」里为支持看图的模型点选「图片」。草稿已保留。')
    return
  }
  const prompt = text || (en.value ? 'Describe each image in order.' : '请按顺序分别说明每张图片的内容。')
  newQuestion.value = ''
  const answered = await ask(prompt, 'chat', group.map(image => image.full))
  if (images.value !== group) return
  if (answered) {
    carried.value = true
    appendNext.value = false
  } else if (!newQuestion.value) {
    newQuestion.value = draft
  }
}

watch(() => props.messages, items => {
  const text = items.find(m => m.role === 'user')?.content
  if (!text) return
  const count = (text.match(/[a-zA-Z]+|[\u3400-\u9fff]/g) || []).length
  void ask(text, count > 600 ? 'summary' : 'selection')
})

async function copyAnswer(text: string) {
  try {
    await navigator.clipboard.writeText(text)
    ElMessage.success(t('explain.copySuccess'))
  } catch {
    ElMessage.error(t('explain.copyFailed'))
  }
}
const copyQuestion = copyAnswer

defineExpose({
  reset(changingModel = false) {
    const keepDraft = changingModel && !isLoading.value && !carried.value && (images.value.length || pending.value)
    reset()
    if (!keepDraft) {
      clear()
      newQuestion.value = ''
    }
  },
  focus
})
</script>

<style scoped>
.selectable-text {
  user-select: text;
  -webkit-user-select: text;
  -moz-user-select: text;
  -ms-user-select: text;
}

.el-input {
  flex: 1;
}

.option-item {
  height: 100%;
  position: relative;
}
</style> 