<script setup lang="ts">
import {computed,nextTick,onMounted,onUnmounted,ref,shallowRef} from 'vue'
import {invoke} from '@tauri-apps/api/core'
import {useI18n} from 'vue-i18n'
import {ArrowLeft,ArrowDown,ArrowUp,Plus,Search,Refresh,Close,Rank,Picture} from '@element-plus/icons-vue'
import {ElMessage} from 'element-plus'
import {addManual,canSetVision,clone,composing,display,mergeCatalog,providerName,root,seed,selectedModels,toggleVision,visionFor,type Provider,type Remote} from '../../utils/platforms'
import BrandMark from './BrandMark.vue'
const props=defineProps<{provider:Provider,secret:string,editing:boolean,active:string,busy:boolean}>()
const emit=defineEmits<{back:[],save:[value:Provider]}>()
const {locale}=useI18n()
const en=computed(()=>locale.value==='en')
const say=(cn:string,english:string)=>en.value?english:cn
const draft=ref(clone(props.provider))
seed(draft.value)
const selectedTab=ref(false)
const query=ref('')
const manual=ref(false)
const manualId=ref('')
const typing=ref<HTMLInputElement>()
const list=ref<HTMLElement>()
const fetching=ref(false)
const problem=ref('')
const dragged=ref('')
const over=ref('')
const loaded=shallowRef(false)
const limit=ref(70)
const checked=computed(()=>new Set(draft.value.selected))
const matches=computed(()=>{
  const p=draft.value
  const src=selectedTab.value?selectedModels(p):p.models
  const words=query.value.toLowerCase().trim().split(/\s+/)
  return src.filter(m=>{
    const text=(display(m)+' '+m.id).toLowerCase()
    return words.every(w=>text.includes(w))
  })
})
const manualOk=computed(()=>/^\S{1,256}$/.test(manualId.value.trim()))
function toggle(id:string){
  if(id===props.active)return
  const order=draft.value.selected
  const i=order.indexOf(id)
  if(i<0)order.push(id)
  else order.splice(i,1)
}
function move(id:string,target:number){
  const ids=draft.value.selected
  const i=ids.indexOf(id)
  if(i<0||target<0||target>=ids.length)return
  ids.splice(i,1);ids.splice(target,0,id)
}
function drop(target:string){
  move(dragged.value,draft.value.selected.indexOf(target))
  dragged.value=over.value=''
}
function pageTop(){
  limit.value=70
  if(list.value)list.value.scrollTop=0
}
function tab(value:boolean){selectedTab.value=value;manual.value=false;query.value='';pageTop()}
function scroll(){
  const el=list.value
  if(el && el.scrollHeight-el.clientHeight-el.scrollTop<100)limit.value+=70
}
async function flip(){
  if(manual.value){manual.value=false;return}
  manual.value=true;manualId.value=query.value.trim();query.value=''
  await nextTick();typing.value?.focus();typing.value?.select()
}
async function add(){
  if(!manualOk.value)return
  const id=manualId.value.trim(),p=draft.value
  if(!addManual(p,id)){
    ElMessage.warning(say('已达到 10,000 个模型的保存上限','This provider has reached the 10,000-model limit'))
    return
  }
  tab(true);limit.value=Math.max(p.selected.length,70)
  await nextTick()
  if(list.value)list.value.scrollTop=list.value.scrollHeight
}
async function refresh(explicit=false){
  if(fetching.value)return
  const p=draft.value
  fetching.value=true;problem.value=''
  try{
    const rows=await invoke<Remote[]>('list_models',{id:p.id,base:root(p.url),apiKey:props.secret.trim()})
    if(!loaded.value)return
    mergeCatalog(p,rows)
    if(explicit)ElMessage.success(say('目录已更新，已选模型保持不变','Updated catalog. Your picks are unchanged.'))
  }catch(e){problem.value=String(e)}
  finally{fetching.value=false}
}
onMounted(()=>{
  loaded.value=true
  const p=draft.value
  if(p.kind!=='custom'&&(p.auth||props.secret||p.kind==='router')&&Date.now()-p.fetched>86400000)void refresh()
})
onUnmounted(()=>loaded.value=false)
</script>

<template>
 <div class="catalog-page" @keydown.esc.stop="manual?manual=false:query?query='':emit('back')">
  <div class="topline">
   <button class="text-btn" @click="emit('back')"><el-icon><ArrowLeft/></el-icon>{{editing?say('平台设置','Provider'):say('大模型设置','Model Settings')}}</button>
   <span class="muted">{{say('仅显示已勾选的模型','Only checked models appear in the switcher')}}</span>
  </div>
  <div class="heading-line">
   <div class="identity"><BrandMark :kind="draft.kind"/><h2 class="clip">{{providerName(draft,en)||say('自定义平台','Custom provider')}}</h2></div>
   <button class="text-btn" data-testid="manual" @click="flip"><el-icon><component :is="manual?ArrowLeft:Plus"/></el-icon>{{manual?say('返回搜索','Search'):say('手动添加','Add by ID')}}</button>
  </div>
  <div v-if="manual" class="inline">
   <input v-model="manualId" ref="typing" @keydown.enter="!composing($event)&&add()" class="input" maxlength="256" :placeholder="say('输入完整的模型 ID','Enter a model ID')" autocomplete="off" spellcheck="false"/>
   <button class="action primary" type="button" @click="add" :disabled="!manualOk">{{say('添加并选中','Add & select')}}</button>
  </div>
  <label v-else class="searchbox">
   <el-icon><Search/></el-icon>
   <input v-model="query" data-testid="catalog-query" :placeholder="say('搜索模型名称或 ID','Search name or model ID')" @input="pageTop" autocomplete="off" spellcheck="false"/>
   <button v-if="query" class="icon-btn" :aria-label="say('清空','Clear')" @click.prevent="query='';pageTop()"><el-icon><Close/></el-icon></button>
  </label>
  <section class="surface catalog-box">
   <div class="tabs">
    <button :aria-pressed="!selectedTab" @click="tab(false)">{{say('全部模型','All models')}} <span>{{draft.models.length}}</span></button>
    <button data-testid="chosen-tab" :aria-pressed="selectedTab" @click="tab(true)">{{say('已选','Selected')}} <span>{{draft.selected.length}}</span></button>
    <button class="text-btn" data-testid="refresh" :disabled="fetching||!draft.url.trim()" @click="refresh(true)"><el-icon :class="{'is-loading':fetching}"><Refresh/></el-icon>{{fetching?say('获取中','Loading'):say('刷新','Refresh')}}</button>
   </div>
   <div v-if="problem" class="problem" role="status">{{problem}} · {{say('可手动添加','You can add IDs manually')}}</div>
   <div v-else-if="selectedTab&&!query&&draft.selected.length>1" class="subnote">{{say('拖动或点箭头调整切换顺序','Drag or use arrows to reorder')}}</div>
   <div ref="list" class="catalog-scroll" @scroll="scroll">
    <div v-for="(m,i) in matches.slice(0,limit)" :key="m.id" class="catalog-line"
      :class="{'drop-target':over===m.id}" :draggable="selectedTab&&!query"
      @dragstart="dragged=m.id;$event.dataTransfer?.setData('text/plain',m.id)" @dragend="dragged=over=''"
      @dragover.prevent="dragged&&(over=m.id)" @drop.prevent="drop(m.id)">
     <el-icon v-if="selectedTab&&!query" class="handle"><Rank/></el-icon>
     <label :title="m.id===active?say('先切换到其他模型再移除','Switch models before removing this one'):m.id">
      <input type="checkbox" :aria-label="m.id" :checked="checked.has(m.id)" :disabled="m.id===active" @change="toggle(m.id)"/>
      <span class="grow"><b class="clip">{{display(m)}}</b><small v-if="display(m)!==m.id" class="clip">{{m.id}}</small></span>
     </label>
     <button v-if="checked.has(m.id)&&canSetVision(draft,m)" type="button" class="vision-toggle"
       :aria-pressed="!!visionFor(draft,m)" :aria-label="display(m)+' · '+say('图片输入','Image input')"
       :title="visionFor(draft,m)?say('关闭图片输入','Disable image input'):say('标记为支持图片输入','Mark as accepting images')"
       @click="toggleVision(draft,m)">
      <el-icon><Picture/></el-icon>{{say('图片','Images')}}
     </button>
     <span v-else-if="visionFor(draft,m)" class="vision-badge" role="img"
       :title="say('支持图片输入','Accepts images')" :aria-label="say('支持图片输入','Accepts images')">
      <el-icon><Picture/></el-icon>
     </span>
     <span v-if="m.id===active" class="using">{{say('使用中','Active')}}</span>
     <span v-else-if="m.manual||m.unavailable" class="muted">{{m.manual?say('手动','Manual'):say('未收录','Unlisted')}}</span>
     <div v-if="selectedTab&&!query" class="sort">
      <button :disabled="i===0" class="icon-btn" :aria-label="say('上移','Move up')" @click="move(m.id,i-1)"><el-icon><ArrowUp/></el-icon></button>
      <button :disabled="i===matches.length-1" class="icon-btn" :aria-label="say('下移','Move down')" @click="move(m.id,i+1)"><el-icon><ArrowDown/></el-icon></button>
     </div>
    </div>
    <div v-if="!matches.length" class="empty">
     <p>{{query?say('没有匹配的模型','No matching models'):fetching?say('正在获取模型列表…','Fetching catalog…'):say('还没有模型','No models yet')}}</p>
     <button v-if="!manual" class="text-btn" @click="selectedTab?tab(false):flip()">{{selectedTab?say('查看全部','Browse all'):say('手动添加模型 ID','Enter model ID')}}</button>
    </div>
   </div>
  </section>
  <div class="actions">
   <span class="grow muted" aria-live="polite">{{say('已选','Selected')}} <strong>{{draft.selected.length}}</strong> {{say('个模型','')}}</span>
   <button class="action" :disabled="busy" @click="emit('back')">{{say('取消','Cancel')}}</button>
   <button class="action primary" data-testid="save-list" :disabled="busy" @click="emit('save',draft)">{{editing?say('完成选择','Done'):say('保存','Save')}}</button>
  </div>
 </div>
</template>

<style scoped>
.catalog-line .vision-toggle,.vision-badge{
  display:inline-flex;align-items:center;flex:none;gap:4px;border-radius:7px;
  color:var(--accent);background:var(--pale);padding:5px;font-size:12px;line-height:15px
}
.catalog-line .vision-toggle{padding:5px 8px}
.catalog-line .vision-toggle[aria-pressed="false"]{color:var(--sub);background:#f3f5f8}
.catalog-line .vision-toggle:hover{box-shadow:inset 0 0 0 1px var(--focus)}
</style>
