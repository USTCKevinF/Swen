<template>
  <div class="w-4/5 mx-auto">
    <div class="grid grid-cols-[repeat(auto-fit,minmax(300px,1fr))] gap-5">
      <div class="bg-white p-2">
        <div class="flex items-center gap-2 mb-4">
          <el-icon class="text-lg text-primary"><Pointer /></el-icon>
          <h3 class="m-0 text-[15px] font-medium text-gray-800">{{ t('settings.shortcut.selectionShortcut') }}</h3>
        </div>
        <el-input
          v-model="selectionTranslate"
          :placeholder="t('settings.shortcut.clickToInput')"
          @keydown="(e: KeyboardEvent) => keyDown(e, setSelectionTranslate)"
          @focus="() => handleFocus(selectionTranslate, setSelectionTranslate)"
        >
          <template #append>
            <el-button
              type="primary"
              v-if="selectionTranslate"
              @click="registerHandler('shortcut_text_selection', selectionTranslate)"
            >
              {{ t('settings.shortcut.save') }}
            </el-button>
          </template>
        </el-input>
      </div>

      <div class="bg-white p-2">
        <div class="flex items-center gap-2 mb-4">
          <el-icon class="text-lg text-primary"><Crop /></el-icon>
          <h3 class="m-0 text-[15px] font-medium text-gray-800">{{ t('settings.shortcut.screenshotShortcut') }}</h3>
        </div>
        <el-input
          v-model="ocr"
          :placeholder="t('settings.shortcut.clickToInput')"
          @keydown="(e: KeyboardEvent) => keyDown(e, setOcr)"
          @focus="() => handleFocus(ocr, setOcr)"
        >
          <template #append>
            <el-button
              type="primary"
              v-if="ocr"
              @click="registerHandler('shortcut_screenshot_ocr', ocr)"
            >
              {{ t('settings.shortcut.save') }}
            </el-button>
          </template>
        </el-input>
      </div>

      <div class="bg-white p-2">
        <div class="flex items-center gap-2 mb-4">
          <el-icon class="text-lg text-primary"><Crop /></el-icon>
          <h3 class="m-0 text-[15px] font-medium text-gray-800">{{ t('settings.shortcut.callSwenShortcut') }}</h3>
        </div>
        <el-input
          v-model="callSwen"
          :placeholder="t('settings.shortcut.clickToInput')"
          @keydown="(e: KeyboardEvent) => keyDown(e, setCallSwen)"
          @focus="() => handleFocus(callSwen, setCallSwen)"
        >
          <template #append>
            <el-button
              type="primary"
              v-if="callSwen"
              @click="registerHandler('shortcut_app_activation', callSwen)"
            >
              {{ t('settings.shortcut.save') }}
            </el-button>
          </template>
        </el-input>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref } from 'vue'
import { ElMessage } from 'element-plus'
import { invoke } from '@tauri-apps/api/core'
import { Pointer, Crop } from '@element-plus/icons-vue'
import { isWindows } from '../../utils/desktop'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()

const keyMap = {
  Backquote: '`',
  Backslash: '\\',
  BracketLeft: '[',
  BracketRight: ']',
  Comma: ',',
  Equal: '=',
  Minus: '-',
  Plus: 'PLUS',
  Period: '.',
  Quote: "'",
  Semicolon: ';',
  Slash: '/',
  Backspace: 'Backspace',
  CapsLock: 'Capslock',
  ContextMenu: 'Contextmenu',
  Space: 'Space',
  Tab: 'Tab',
  Convert: 'Convert',
  Delete: 'Delete',
  End: 'End',
  Help: 'Help',
  Home: 'Home',
  PageDown: 'Pagedown',
  PageUp: 'Pageup',
  Escape: 'Esc',
  PrintScreen: 'Printscreen',
  ScrollLock: 'Scrolllock',
  Pause: 'Pause',
  Insert: 'Insert',
  Suspend: 'Suspend'
}

// 输入框只编辑草稿。提交成功后，后端才会替换全局快捷键并保存设置。
function binding() {
  const draft = ref<string>()
  const set = (value: string) => { draft.value = value }
  return { draft, set, saved: '', busy: false }
}

const bindings = {
  shortcut_text_selection: binding(),
  shortcut_screenshot_ocr: binding(),
  shortcut_app_activation: binding()
}

async function loadShortcuts() {
  try {
    const saved = await invoke<Record<keyof typeof bindings, string>>('load_shortcuts')
    for (const name of Object.keys(bindings) as (keyof typeof bindings)[]) {
      const state = bindings[name]
      state.saved = isWindows
        ? saved[name].replace(/\bOption\+/gi, 'Alt+').replace(/\b(?:Command|Cmd|Super)\+/gi, 'Win+')
        : saved[name]
      if (state.draft.value === undefined) state.set(state.saved)
    }
    return true
  } catch {
    ElMessage.error('无法读取快捷键设置')
    return false
  }
}
const loaded = loadShortcuts()

const { draft: selectionTranslate, set: setSelectionTranslate } = bindings.shortcut_text_selection
const { draft: ocr, set: setOcr } = bindings.shortcut_screenshot_ocr
const { draft: callSwen, set: setCallSwen } = bindings.shortcut_app_activation
const keyDown = (e: KeyboardEvent, setKey: (value: string) => void) => {
  e.preventDefault()
  if (e.keyCode === 8) {
    setKey('')
    return
  }

  const modifiers = []
  if (e.ctrlKey) modifiers.push('Ctrl')
  if (e.shiftKey) modifiers.push('Shift')
  if (e.metaKey) modifiers.push(isWindows ? 'Win' : 'Command')
  if (e.altKey) modifiers.push(isWindows ? 'Alt' : 'Option')

  let code = e.code
  if (code.startsWith('Key')) {
    code = code.substring(3)
  } else if (code.startsWith('Digit')) {
    code = code.substring(5)
  } else if (code.startsWith('Numpad')) {
    code = 'Num' + code.substring(6)
  } else if (code.startsWith('Arrow')) {
    code = code.substring(5)
  } else if (code.startsWith('Intl')) {
    code = code.substring(4)
  } else if (/F\d+/.test(code)) {
    // 保持F键不变
  } else if (keyMap[code as keyof typeof keyMap] !== undefined) {
    code = keyMap[code as keyof typeof keyMap]
  } else {
    code = ''
  }

  if (!code) return
  setKey([...modifiers, code].join('+'))
}

const handleFocus = (currentKey: string | undefined, _setKey: (value: string) => void) => {
  if (currentKey && document.activeElement instanceof HTMLInputElement) {
    document.activeElement.select()
  }
}

const registerHandler = async (name: keyof typeof bindings, key: string) => {
  const state = bindings[name]
  if (state.busy) return
  state.busy = true
  try {
    if (!await loaded) return
    // global-hotkey accepts Super for the Windows logo key.
    const shortcut = isWindows ? key.trim().replace(/\bWin\+/gi, 'Super+') : key.trim()
    await invoke('update_shortcut_from_frontend', { name, shortcut })
    state.saved = key.trim()
    ElMessage.success('快捷键注册成功')
  } catch (error) {
    ElMessage.error(String(error))
  } finally {
    if (state.saved && state.draft.value === key) state.set(state.saved)
    state.busy = false
  }
}
</script>

<style>
.el-input :deep(.el-input__wrapper) {
  @apply shadow-[0_0_0_1px_#e4e4e4_inset];
}

.el-input :deep(.el-input__wrapper:hover) {
  @apply shadow-[0_0_0_1px_var(--el-color-primary)_inset];
}

.el-input :deep(.el-input__wrapper.is-focus) {
  @apply shadow-[0_0_0_1px_var(--el-color-primary)_inset];
}
</style>