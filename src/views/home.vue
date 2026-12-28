<script setup lang="ts">
import { onMounted,onUnmounted,ref,shallowRef,provide } from 'vue'
import { ElMessage } from 'element-plus'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { invoke } from '@tauri-apps/api/core'
import { listen,type UnlistenFn } from '@tauri-apps/api/event'
import DeepseekExplanation from '../components/explain/DeepseekExplanation.vue'
import { loadConfig,watchConfig,type Config } from '../utils/chat'

const win=getCurrentWindow()
const deepseekExplanationRef=ref<InstanceType<typeof DeepseekExplanation>>()
const config=shallowRef<Config|null>(null)
provide('chat-config',config)
const messages=ref<import('../utils/chat').Message[]>([])
const isFavorite=ref(false)
function handleFavoriteClick(){
  isFavorite.value=!isFavorite.value
  ElMessage({
    message:isFavorite.value?'收藏成功':'已取消收藏',
    type:isFavorite.value?'success':'info',
    duration:2000
  })
}
const isPinned=ref(false)
const handlePinClick=()=>{isPinned.value=!isPinned.value}
const cleanup: UnlistenFn[]=[]
let blurTimer=0
let latest=0
let loaded=false
let revision=0
let previous:Config|null=null
let reading=false
let session=0
function resetChat(changingModel=false){
  session++
  clearTimeout(blurTimer)
  deepseekExplanationRef.value?.reset(changingModel)
  messages.value=[]
}
function refocus(){
  clearTimeout(blurTimer)
  deepseekExplanationRef.value?.focus()
  if(loaded && !config.value && !reading)void reload()
  if(config.value?.auth && config.value.providerId)void invoke('warm_chat').catch(()=>{})
}
async function drain(){
  if(!loaded || !config.value)return
  const current=session
  const item=await invoke<{requestId:number,payload:string,notice?:string}|null>('take_input')
  if(current===session && item && item.requestId>latest){
    latest=item.requestId
    clearTimeout(blurTimer)
    if(item.notice){
      ElMessage.warning(item.notice)
      return
    }
    deepseekExplanationRef.value?.reset()
    messages.value=[{role:'user',content:item.payload.trim()}]
  }
}
async function reload(){
  const version=++revision
  // Don't let a quick Enter after changing provider send to the old address.
  reading=true
  config.value=null
  let next:Config
  try{
    next=await loadConfig()
  }catch{
    if(version===revision)ElMessage.warning('暂时无法读取模型设置，请重新打开窗口或检查设置')
    return
  }finally{
    if(version===revision)reading=false
  }
  if(version!==revision)return
  if(previous && (previous.baseURL!==next.baseURL || previous.model!==next.model ||
    previous.apiKey!==next.apiKey || previous.providerId!==next.providerId || previous.auth!==next.auth))resetChat(true)
  previous=next
  config.value=next
  if(loaded)await drain()
}
onMounted(async()=>{
  cleanup.push(...await Promise.all([
    listen('input-ready',drain),
    watchConfig(reload),
    win.onMoved(()=>clearTimeout(blurTimer)),
    win.onFocusChanged(({payload})=>{
      if(payload)refocus()
      else if(!isPinned.value){
        clearTimeout(blurTimer)
        blurTimer=window.setTimeout(()=>{if(!isPinned.value)void win.hide()},100)
      }
    }),
    win.onCloseRequested(async e=>{e.preventDefault();resetChat();await win.hide()})
  ]))
  await reload()
  loaded=true
  await drain()
  if(await win.isVisible())refocus()
})
onUnmounted(()=>{revision++;session++;loaded=false;clearTimeout(blurTimer);cleanup.forEach(f=>f())})

</script>

<template>
  <div class="h-full rounded-lg backdrop-blur-sm relative bg-[#f9f9f9]">
    <el-container class="h-full">
      <el-header class="h-10 fixed top-0 left-0 right-0 z-10 flex items-center justify-end px-2" data-tauri-drag-region='true'>
        <div class="flex items-center gap-2">
          <div class="cursor-pointer" @click="handleFavoriteClick">
            <!-- <el-icon :class="[{ 'text-yellow-400': isFavorite }, 'star-icon']" :size="25">
              <StarFilled/>
            </el-icon> -->
          </div>
          <div class="cursor-pointer" @click="handlePinClick">
            <img 
              src="/logo/pin.svg"
              class="w-6 h-6 opacity-30 hover:opacity-60 transition-opacity duration-200"
              :alt="isPinned ? 'Pinned' : 'Not Pinned'"
              :title="isPinned ? '取消钉住窗口' : '钉住窗口'"
              :class="{ 'pin-active': isPinned }"
            />
          </div>
        </div>
      </el-header>
      <el-main class="p-3 mt-8 overflow-y-auto">
        <DeepseekExplanation 
          ref="deepseekExplanationRef"
          :messages="messages"
        />
      </el-main>
    </el-container>
  </div>
</template>


<style>
:global(body) {
  height: 100vh;
  overflow: hidden;
}

.el-icon {
  opacity: 0.4;
  transition: all 0.15s ease;
}

.el-icon:hover {
  opacity: 0.6;
}

.text-yellow-400 {
  opacity: 0.8;
}

.md-editor-preview-wrapper {
  @apply relative flex-1 box-border overflow-auto px-4;
}

.md-editor-preview {
  @apply text-sm break-all overflow-hidden;
}

.md-editor-preview ol, .md-editor-preview ul {
  @apply pl-3;
}

.options-section {
  @apply flex-1 flex flex-col gap-2.5 w-full;
}

.option-item {
  @apply rounded-lg overflow-hidden bg-gray-50;
}

.option-header {
  @apply text-sm py-2 px-3 flex justify-between items-center bg-[#ededed] cursor-pointer;
}

.arrow {
  @apply w-3 h-3 transition-transform duration-300 ease-in-out;
}

.arrow.active {
  @apply rotate-180;
}

.custom-md-preview {
  @apply w-full text-xs bg-gray-100;
}

.katex-error {
  @apply text-black;
}

.loading-icon {
  @apply inline-flex items-center;
}

.spinner {
  @apply w-3 h-3 border-2 border-gray-200 border-t-blue-500 rounded-full animate-spin;
}

.header-actions {
  @apply flex items-center gap-3;
}

.copy-button {
  @apply px-3 py-1 bg-gray-50 border border-gray-300 rounded-lg cursor-pointer text-sm text-gray-600
         hover:bg-gray-100 hover:border-gray-400 active:bg-gray-200 active:translate-y-px
         flex items-center justify-center min-w-[80px] h-7 transition-all duration-200;
}

.el-header {
  display: flex;
  align-items: center;
  padding: 0 8px;
}

.pin-active {
  filter: invert(40%) sepia(60%) saturate(1000%) hue-rotate(190deg) brightness(100%) contrast(100%);
  transform: rotate(45deg);
  opacity: 0.8;
}

.star-icon {
  opacity: 0.2;
  transition: all 0.15s ease;
}

.star-icon.text-yellow-400 {
  opacity: 0.8;
  color: #facc15;
}

/* 添加以下样式来禁止选中 */
.h-full {
  user-select: none;
  -webkit-user-select: none;
  -moz-user-select: none;
  -ms-user-select: none;
}

/* 允许输入框内的文本可以选中 */
.el-input textarea {
  user-select: text;
  -webkit-user-select: text;
  -moz-user-select: text;
  -ms-user-select: text;
}

</style>
