<script setup lang="ts">
import {computed,ref,nextTick,onMounted,onUnmounted} from 'vue'
import {useI18n} from 'vue-i18n'
import {ElMessage} from 'element-plus'
import {invoke} from '@tauri-apps/api/core'
import {Plus,Minus,ArrowDown,ArrowRight,Setting,Check,Search,Close,Refresh} from '@element-plus/icons-vue'
import {readBook,watchSelection,composing,selectedGroups,searchGroups,providerName,display,customProvider,capabilities,type Book,type Provider,type Model} from '../../utils/platforms'
import {isWindows} from '../../utils/desktop'
import BrandMark from './BrandMark.vue'
import ModelCatalog from './ModelCatalog.vue'
import ProviderForm from './ProviderForm.vue'
import './platform.css'

const {t,locale}=useI18n()
const en=computed(()=>locale.value==='en')
const say=(cn:string,english:string)=>en.value?english:cn
const legacyWarning=computed(()=>isWindows
  ? say('凭据管理器不可用，仍在沿用旧配置。更换密钥可重新保存。','Credential Manager is unavailable. Replace the legacy key to save it again.')
  : say('钥匙串不可用，仍在沿用旧配置。更换密钥可重新保存。','Keychain is unavailable. Replace the legacy key to save it again.'))
const book=ref<Book>({active:'',model:'',providers:[]})
const providers=computed(()=>book.value.providers)
const current=computed(()=>providers.value.find(x=>x.id===book.value.active))
const model=computed(()=>current.value?.models.find(x=>x.id===book.value.model))
const caps=computed(()=>current.value&&model.value?capabilities(current.value,model.value):undefined)
const edited=ref<Provider|null>(null)
const managing=ref<Provider|null>(null)
const open=ref(false)
const search=ref('')
const ready=ref(false)
const busy=ref(false)
const failure=ref('')
const searchField=ref<HTMLInputElement>()
const panel=ref<HTMLElement>()
const groups=computed(()=>selectedGroups(book.value))
const choices=computed(()=>searchGroups(groups.value,search.value))
const count=computed(()=>groups.value.reduce((s,g)=>s+g.models.length,0))
const labels:Record<string,string>={minimal:'极低',low:'低',medium:'中',high:'高',xhigh:'极高',max:'最高'}
function levelName(level:string){return en.value?level.charAt(0).toUpperCase()+level.slice(1):labels[level]||level}
function summary(p:Provider,m:Model){
  const s=capabilities(p,m)
  return !s.supported?say('平台默认','Default'):!s.on?say('思考已关','Off'):s.level?say('思考 · ','Effort · ')+levelName(s.level):say('思考已开','On')
}
let generation=0
async function reload(){
  const id=++generation
  try{
    const data=await readBook()
    if(generation===id){book.value=data;ready.value=true;failure.value=''}
  }catch(e){failure.value=String(e)}
}
let stop:(()=>void)|undefined
let disposed=false
onMounted(async()=>{
  stop=await watchSelection(({active,model})=>{
    if(!ready.value){void reload();return}
    // Provider edits and preference writes return their result directly.
    // A tray switch only changes the selection, never the catalog.
    book.value.active=active
    book.value.model=model
    if(current.value)current.value.last=model
  })
  if(disposed){stop();return}
  await reload()
})
onUnmounted(()=>{disposed=true;stop?.()})
function close(){
  edited.value=managing.value=null
  open.value=false;search.value=''
}
function openEditor(p?:Provider){
  if(busy.value)return
  close();edited.value=p||customProvider()
}
function manage(p:Provider){
  if(busy.value)return
  close();managing.value=p
}
async function picker(){
  if(busy.value)return
  if(!count.value){openEditor(providers.value[0]);return}
  search.value='';open.value=!open.value
  await nextTick();searchField.value?.focus()
}
async function act(run:()=>Promise<Book>,message=''){
  if(busy.value)return
  busy.value=true
  try{
    const data=await run()
    ++generation
    book.value=data
    close()
    if(message)ElMessage.success({message,duration:1350})
  }catch(e){ElMessage.error(String(e));await reload()}
  finally{busy.value=false}
}
function choose(p:Provider,id:string){
  void act(()=>invoke('switch_model',{id:p.id,model:id}),say('已切换至 ','Switched to ')+providerName(p,en.value))
}
function pickFirst(e:KeyboardEvent){
 if(composing(e))return
 const group=choices.value[0]
 if(group)choose(group.provider,group.models[0].id)
}
function save(p:Provider,key='',activate:string|null=null,empty=p.auth==='anonymous'){
  void act(()=>invoke('save_provider',{provider:p,newKey:key,activate,allowEmpty:empty}),t('settings.model.saveSuccess'))
}
function remove(deactivate:boolean){
  if(edited.value)void act(()=>invoke('remove_provider',{id:edited.value!.id,deactivate}),t('settings.model.saveSuccess'))
}
async function adjust(diff:Pick<Model,'thinking'|'level'|'turns'>){
  const target=model.value
  if(!current.value||!target||busy.value)return
  busy.value=true
  try{
    const saved=await invoke<Model>('update_model_preferences',{id:current.value.id,model:target.id,...diff})
    Object.assign(target,saved)
  }catch(e){ElMessage.error(String(e));await reload()}
  finally{busy.value=false}
}
function toggle(){
  if(caps.value&&!caps.value.required)adjust({thinking:!caps.value.on,level:caps.value.level})
}
function step(n:number){adjust({turns:Math.min(16,Math.max(1,(model.value?.turns||6)+n))})}
function outside(e:Event){if(!panel.value?.contains(e.target as Node))open.value=false}
onMounted(()=>document.addEventListener('pointerdown',outside))
onUnmounted(()=>document.removeEventListener('pointerdown',outside))
</script>

<template>
 <div class="platform-ui" :lang="en?'en':'zh'" @keydown.esc="open=false">
  <div v-if="failure" class="problem">{{failure}} <button class="text-btn" @click="reload">{{say('重试','Retry')}}</button></div>
  <ProviderForm v-else-if="edited" :provider="edited" :active="edited.id===book.active?book.model:''" :is-new="!providers.some(x=>x.id===edited!.id)" :busy="busy" @back="close" @save="save" @remove="remove"/>
  <ModelCatalog v-else-if="managing" :provider="managing" :active="managing.id===book.active?book.model:''" secret="" :editing="false" :busy="busy" @back="close" @save="save"/>
  <div v-else-if="ready" class="home-settings">
   <div class="heading-line page-title">
    <h2>{{t('settings.model.title')}}</h2>
    <span class="muted">{{say('下次提问时生效','Applies to your next question')}}</span>
   </div>
   <section class="surface main-card">
    <div class="picker" ref="panel">
     <button class="model-trigger" :disabled="busy" data-testid="switch" :aria-expanded="open" @click="picker">
      <template v-if="current&&model">
       <BrandMark :kind="current.kind"/>
       <span class="grow"><b class="clip" :title="model.id">{{display(model)}}</b><small class="clip">{{providerName(current,en)}}</small></span>
      </template>
      <span v-else class="grow">{{say('选择一个模型开始使用','Choose a model to begin')}}</span>
      <span class="text-btn">{{count?say('切换模型','Switch model'):say('配置平台','Set up')}}<el-icon><ArrowDown/></el-icon></span>
     </button>
     <div v-if="open" class="model-menu">
      <div class="searchbox"><el-icon><Search/></el-icon><input ref="searchField" v-model="search" :placeholder="say('搜索已选模型或平台','Search selected models or providers')" @keydown.enter="pickFirst"/><button class="icon-btn" :aria-label="say('关闭','Close')" @click="open=false"><el-icon><Close/></el-icon></button></div>
      <div class="switch-scroll">
       <div v-for="g in choices" :key="g.provider.id" class="model-group">
        <div class="group-head"><BrandMark :kind="g.provider.kind"/><span class="grow clip">{{providerName(g.provider,en)}}</span>
          <button class="text-btn" @click="manage(g.provider)">{{say('管理模型','Manage')}}</button></div>
        <button v-for="m in g.models" :key="m.id" class="model-choice" :data-model="m.id" :data-provider="g.provider.id" :aria-pressed="book.active===g.provider.id&&book.model===m.id" :title="m.id" @click="choose(g.provider,m.id)">
          <span class="grow clip">{{display(m)}}</span><small>{{summary(g.provider,m)}}</small>
          <el-icon><Check v-if="book.active===g.provider.id&&book.model===m.id"/></el-icon>
        </button>
       </div>
       <div class="empty" v-if="!choices.length">{{say('没有匹配的已选模型，请在平台中添加','No match. Add models in provider settings.')}}</div>
      </div>
     </div>
    </div>
    <template v-if="current&&model&&caps">
     <div class="pref">
      <span>{{say('深度思考','Thinking')}}</span>
      <div v-if="caps.supported" class="inline">
       <span class="muted" v-if="caps.required">{{say('必须开启','Required')}}</span>
       <select v-if="caps.on&&caps.allowed.length" :value="caps.level" :disabled="busy" :aria-label="say('思考强度','Reasoning effort')" class="input effort" @change="adjust({level:($event.target as HTMLSelectElement).value,thinking:true})">
        <option v-for="l in caps.allowed" :key="l" :value="l">{{en?levelName(l):levelName(l)+' · '+l}}</option>
       </select>
       <button class="toggle" role="switch" :aria-label="say('深度思考','Thinking')" :aria-checked="caps.on" :disabled="busy||caps.required" @click="toggle"/>
      </div>
      <span class="muted" v-else>{{say('跟随平台默认设置','Provider default')}}</span>
     </div>
     <div class="pref">
      <span>{{say('最大上下文轮数','Context turns')}}</span>
      <div class="turns">
       <button :disabled="busy||(model.turns||6)<=1" aria-label="−" @click="step(-1)"><el-icon><Minus/></el-icon></button>
       <output>{{model.turns||6}}</output>
       <button :disabled="busy||(model.turns||6)>=16" aria-label="+" @click="step(1)"><el-icon><Plus/></el-icon></button>
      </div>
     </div>
    </template>
   </section>
   <section class="surface provider-list">
    <div class="pref"><h3>{{say('服务平台','Providers')}}</h3>
      <button class="text-btn" data-testid="add" @click="openEditor()"><el-icon><Plus/></el-icon>{{say('添加平台','Add provider')}}</button>
    </div>
    <div v-for="p in providers" :key="p.id" class="provider-row">
     <button class="identity grow" :data-edit="p.id" @click="openEditor(p)">
      <BrandMark :kind="p.kind"/><span class="clip">{{providerName(p,en)}}</span>
      <span class="using" v-if="p.id===book.active">{{say('使用中','Active')}}</span>
     </button>
     <button v-if="p.auth" :data-manage="p.id" class="text-btn" @click="manage(p)">
      {{p.selected.length?(en?p.selected.length+' selected':'已选 '+p.selected.length+' 个模型'):say('选择模型','Select models')}}<el-icon><ArrowRight/></el-icon>
     </button>
     <button v-else class="text-btn muted" @click="openEditor(p)">{{say('未配置','Set up')}}</button>
     <button class="icon-btn" :aria-label="providerName(p,en)+' '+say('设置','settings')" @click="openEditor(p)"><el-icon><Setting/></el-icon></button>
    </div>
   </section>
   <p v-if="current?.auth==='legacy'" class="subnote">{{legacyWarning}}</p>
  </div>
  <div v-else class="empty"><el-icon class="is-loading"><Refresh/></el-icon></div>
 </div>
</template>
