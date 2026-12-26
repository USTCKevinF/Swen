import { computed, onUnmounted, reactive, ref, shallowRef, type InjectionKey } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { ElMessage } from 'element-plus'

interface Preferences {
  language: 'zh' | 'en'
  windowPosition: 'center' | 'followMouse' | 'remember'
  rememberSize: boolean
}

export const preferencesKey: InjectionKey<ReturnType<typeof usePreferences>> = Symbol('preferences')

// One instance per window, shared across settings tabs. Only v-model setters save.
export function usePreferences(label: string) {
  const saved = reactive<Preferences>({ language: 'zh', windowPosition: 'center', rememberSize: false })
  const isConfigLoaded = ref(false)
  let disposed = false
  let unlisten: UnlistenFn | undefined

  onUnmounted(() => {
    disposed = true
    unlisten?.()
  })

  async function load() {
    if (!label) return
    let languageChanged = false
    if (label !== 'settings') {
      try {
        unlisten = await listen<string>('language_changed', ({ payload }) => {
          if (!disposed && (payload === 'zh' || payload === 'en')) {
            languageChanged = true
            saved.language = payload
          }
        })
      } catch (error) {
        console.error('无法监听语言变化', error)
      }
      if (disposed) return unlisten?.()
    }
    const { language, ...rest } = await invoke<Partial<Preferences>>('load_preferences')
    if (!languageChanged && language) saved.language = language
    Object.assign(saved, rest)
  }

  const initial = load().catch(() => {
    if (!disposed && label === 'settings') ElMessage.error('无法读取通用设置，已使用默认值')
  }).finally(() => { isConfigLoaded.value = true })

  function binding<K extends keyof Preferences>(key: K) {
    const draft = shallowRef<Preferences[K]>()
    let saving = false

    // New edits replace the draft, never the saved value. Serialize writes per key.
    async function flush() {
      saving = true
      await initial
      while (draft.value !== undefined && draft.value !== saved[key]) {
        const value = draft.value
        try {
          await invoke('save_preference', { key, value })
          saved[key] = value
        } catch {
          if (draft.value !== value) continue
          if (!disposed) ElMessage.error(saved.language === 'en' ? 'Could not save settings' : '通用设置保存失败')
          break
        }
      }
      draft.value = undefined
      saving = false
    }

    return computed({
      get: () => draft.value ?? saved[key],
      set(value: Preferences[K]) {
        draft.value = value
        if (!saving) void flush()
      }
    })
  }

  return {
    language: binding('language'),
    windowPosition: binding('windowPosition'),
    rememberSize: binding('rememberSize'),
    isConfigLoaded
  }
}
