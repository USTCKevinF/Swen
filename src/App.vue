<script setup lang="ts">
import { onMounted, provide, watch } from 'vue'
import { RouterView, useRouter } from 'vue-router'
import { isTauri } from '@tauri-apps/api/core'
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow'
import { useI18n } from 'vue-i18n'
import { preferencesKey, usePreferences } from './composables/usePreferences'

const router = useRouter()
const { locale } = useI18n()
const label = isTauri() ? getCurrentWebviewWindow().label : ''
const preferences = usePreferences(label)
provide(preferencesKey, preferences)
watch(preferences.language, language => { locale.value = language }, { immediate: true })

const routes: Record<string, string> = {
  home: '/home',
  settings: '/settings'
}
onMounted(() => { if (label) void router.push(routes[label] ?? '/') })
</script>

<template>
  <div class="h-full">
    <RouterView />
  </div>
</template>

<style>
html, body {
  height: 100%;
}
.common-layout {
  user-select: none;
}
</style>
