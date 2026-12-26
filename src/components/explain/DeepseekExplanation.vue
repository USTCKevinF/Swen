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
    <div class="flex gap-2 sticky bottom-0 py-1">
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
import {ref,shallowRef,onUnmounted,nextTick,computed,watch,inject,type ShallowRef} from 'vue'
import {ElMessage} from 'element-plus'
import {MdPreview} from 'md-editor-v3'
import 'md-editor-v3/lib/preview.css'
import 'katex/dist/katex.min.css'
import {useI18n} from 'vue-i18n'
import {context,request,type Config,type Message} from '../../utils/chat'
import {promptFor} from '../../utils/prompts'
import {saveChatHistory} from '../../utils/database'

const {t}=useI18n()
const props=defineProps<{messages:Message[]}>()
const config=inject<ShallowRef<Config|null>>('chat-config')!
type Row={question:string,answer:string,model:string}
const chatHistory=ref<Row[]>([])
const history:Message[]=[]
const newQuestion=ref('')
const active=shallowRef<ReturnType<typeof request>|null>(null)
const isLoading=computed(()=>!!active.value)
const deepseekResponse=ref('')
let frame=0
let pending=''
function flush(){
  if(frame)cancelAnimationFrame(frame)
  frame=0
  if(pending){deepseekResponse.value+=pending;pending=''}
}
function reset(){
  active.value?.cancel()
  active.value=null
  flush()
  const rows=chatHistory.value.filter(r=>r.answer)
  if(rows.length){
    const response=rows.map(r=>'Q: '+r.question+'\n\nA: '+r.answer).join('\n\n')
    void saveChatHistory({content:rows[0].question,response,model:rows[rows.length-1].model,timestamp:new Date().toISOString()})
  }
  history.length=0
  chatHistory.value=[]
  newQuestion.value=''
  deepseekResponse.value=''
}
function handleKeyDown(e:KeyboardEvent){
  if(e.isComposing || e.keyCode===229 || isLoading.value || !newQuestion.value.trim())return
  if(!config.value){ElMessage.info('正在读取设置');return}
  const text=newQuestion.value.trim()
  newQuestion.value=''
  void ask(text,'chat')
}
async function ask(text:string,mode:'chat'|'selection'|'summary'){
  const cfg=config.value
  if(!cfg || !text)return
  if(history.length===0)history.push({role:'system',content:promptFor(mode,'zh')})
  const msg:Message={role:'user',content:text}
  const messages=context([...history,msg],cfg.maxContextLength,cfg.contextBudget)
  chatHistory.value.push({question:text,answer:'',model:cfg.model})
  const row=chatHistory.value[chatHistory.value.length-1]
  deepseekResponse.value=''
  const handle=request(cfg,messages,(delta)=>{
    if(active.value!==handle)return
    pending+=delta
    // Render the first received text immediately. Subsequent Markdown updates
    // are merged once per frame; occluded WebViews can pause animation frames.
    if((!deepseekResponse.value && pending.trim()) || document.hidden)flush()
    else if(!frame)frame=requestAnimationFrame(flush)
  })
  active.value=handle
  try {
    const stats=await handle.result
    if(active.value!==handle)return
    flush()
    row.answer=deepseekResponse.value
    if(stats.truncated)ElMessage.warning('回答已达到输出上限')
    history.push(msg,{role:'assistant',content:row.answer})
  }catch(e){
    if(active.value!==handle)return
    flush()
    row.answer=deepseekResponse.value || (e instanceof Error?e.message:String(e))
    if(deepseekResponse.value)ElMessage.warning('回答未完整接收')
  }finally{
    if(active.value===handle){
      active.value=null
      await nextTick()
      if(!active.value && document.hasFocus())focus()
    }
  }
}
watch(()=>props.messages,items=>{
  const text=items.find(m=>m.role==='user')?.content
  if(!text)return
  const count=(text.match(/[a-zA-Z]+|[\u3400-\u9fff]/g)||[]).length
  void ask(text,count>600?'summary':'selection')
})
async function copyAnswer(text:string){
  try{await navigator.clipboard.writeText(text);ElMessage.success(t('explain.copySuccess'))}
  catch{ElMessage.error(t('explain.copyFailed'))}
}
const copyQuestion=copyAnswer
function focus(){document.querySelector<HTMLInputElement>('.option-item input')?.focus()}
defineExpose({reset,focus})
onUnmounted(reset)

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