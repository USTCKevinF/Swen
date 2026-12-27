<script setup lang="ts">
import {ref,computed,onUnmounted,watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {ElMessageBox} from 'element-plus'
import {ArrowLeft,ArrowRight,Lock,Refresh,View,Hide} from '@element-plus/icons-vue'
import {clone,composing,display,root,selectedModels,providerName,type Provider} from '../../utils/platforms'
import {isWindows} from '../../utils/desktop'
import {configFor,request} from '../../utils/chat'
import ModelCatalog from './ModelCatalog.vue'
import BrandMark from './BrandMark.vue'
const props=defineProps<{provider:Provider,active:string,busy:boolean,isNew:boolean}>()
const emit=defineEmits<{back:[],save:[p:Provider,key:string,activate:string|null,empty:boolean],remove:[deactivate:boolean]}>()
const {locale,t}=useI18n()
const en=computed(()=>locale.value==='en')
const say=(zh:string,english:string)=>en.value?english:zh
const savedLabel=computed(()=>isWindows
  ? say('已存入凭据管理器','Saved in Credential Manager')
  : say('已存入钥匙串','Saved in Keychain'))
const keyHint=computed(()=>isWindows
  ? say('保存至 Windows 凭据管理器','Save in Credential Manager')
  : say('填写后保存至 macOS 钥匙串','Save in macOS Keychain'))
const p=ref(clone(props.provider))
const custom=p.value.kind==='custom'
const catalog=ref(false)
const reveal=ref(false)
const secret=ref('')
const editing=ref(!p.value.auth)
const empty=ref(p.value.auth==='anonymous')
const chosen=ref(props.active||p.value.last)
const testInput=ref(t('settings.model.testInput'))
const result=ref('')
const failed=ref(false)
const testRunning=ref(false)
const changedAddress=computed(()=>root(p.value.url)!==root(props.provider.url))
const mustActivate=computed(()=>!!props.active&&changedAddress.value)
const saved=computed(()=>!!p.value.auth&&p.value.auth!=='anonymous'&&!changedAddress.value)
const models=computed(()=>selectedModels(p.value))
const ready=computed(()=>!!p.value.name.trim()&&!!root(p.value.url)&&((saved.value&&!editing.value)||!!secret.value.trim()||empty.value))
const canUse=computed(()=>ready.value&&p.value.selected.includes(chosen.value))
const disabled=computed(()=>props.busy||testRunning.value)
let test:ReturnType<typeof request>|null=null
function completeAli(){
 if(p.value.kind!=='ali')return
 const value=p.value.url.trim()
 if(/^[a-zA-Z0-9-]+$/.test(value)){
   p.value.url='https://'+value+'.cn-beijing.maas.aliyuncs.com/compatible-mode/v1'
 }
}
function ensureSelected(){if(!p.value.selected.includes(chosen.value))chosen.value=p.value.selected[0]||''}
ensureSelected()
watch(()=>root(p.value.url),(url,old)=>{
  if(url===old)return
  secret.value='';reveal.value=false
  // Credentials, model IDs and model preferences belong to a specific endpoint.
  const original=url===root(props.provider.url)?props.provider:null
  Object.assign(p.value,{
    auth:original?.auth||'',extras:original?.extras||'',fetched:original?.fetched||0,
    models:original?clone(original.models):[],selected:original?[...original.selected]:[],last:original?.last||''
  })
  chosen.value=original?(props.active||original.last):''
  ensureSelected()
  editing.value=!saved.value
  empty.value=p.value.auth==='anonymous'
},{flush:'sync'})
watch([chosen,secret,()=>p.value.url,()=>p.value.format,empty,testInput],()=>result.value='')
function onCatalog(next:Provider){
 p.value=next;ensureSelected();catalog.value=false;result.value=''
}
function save(use:boolean){
 if(!ready.value||(use?!canUse.value:mustActivate.value))return
 const next=clone(p.value)
 next.last=chosen.value
 emit('save',next,empty.value?'':secret.value.trim(),use?chosen.value:null,empty.value)
}
async function testConnection(){
 if(!canUse.value||disabled.value||!testInput.value.trim())return
 result.value='';failed.value=false;testRunning.value=true
 try{
   const cfg=configFor(p.value,chosen.value,secret.value)
   let answer=''
   test=request(cfg,[{role:'system',content:'Answer briefly, in one sentence.'},{role:'user',content:testInput.value.trim()}],text=>answer+=text)
   await test.result
   result.value=answer.slice(0,280)
 }catch(e){failed.value=true;result.value=String(e)}
 finally{test=null;testRunning.value=false}
}
async function remove(){
 try{
   const deactivate=!!props.active
   const what=custom?say('将删除该平台、已选模型和保存的密钥。','This deletes the provider, its selected models and saved key. '):
     say('将清除该平台保存的密钥，保留已选模型。','This removes the saved key but keeps your model list. ')
   const warning=deactivate?say('当前模型将停用，重新选择模型后才能提问。','You will need to select a model before asking again.'):''
   await ElMessageBox.confirm(what+warning,
     custom?say('删除平台','Remove provider'):say('清除密钥','Remove key'),
     {confirmButtonText:say('确认','Confirm'),cancelButtonText:say('取消','Cancel'),type:'warning'})
   emit('remove',deactivate)
 }catch{/* dismissed */}
}
onUnmounted(()=>{test?.cancel();secret.value=''})
</script>
<template>
 <ModelCatalog v-if="catalog" :provider="p" :secret="secret" :active="changedAddress?'':active" :busy="busy" editing @save="onCatalog" @back="catalog=false"/>
 <div v-else class="editor-page">
  <div class="topline">
    <button class="text-btn" :disabled="busy" @click="emit('back')"><el-icon><ArrowLeft/></el-icon>{{t('settings.model.title')}}</button>
    <button v-if="!isNew&&(custom||provider.auth)" class="subtle-delete" :disabled="disabled" @click="remove">{{custom?say('删除平台','Remove provider'):say('清除密钥','Remove key')}}</button>
  </div>
  <div class="surface editor">
   <div class="heading-line">
    <div class="identity"><BrandMark :kind="p.kind"/><h2 class="clip">{{isNew?say('添加平台','Add provider'):providerName(p,en)}}</h2></div>
    <span v-if="active" class="using">{{say('使用中','Active')}}</span>
   </div>
   <fieldset :disabled="disabled">
    <div v-if="custom" class="line"><label for="p-name">{{say('平台名称','Name')}}</label><input class="input" id="p-name" maxlength="40" v-model="p.name" :placeholder="say('例如 我的中转站','My provider')"/></div>
    <div class="line"><label for="p-url">Base URL</label>
     <input class="input" id="p-url" v-model="p.url" spellcheck="false" :readonly="!custom&&p.kind!=='ali'" @blur="completeAli" :placeholder="p.kind==='ali'?say('北京业务空间 ID 或完整 Base URL','Beijing workspace ID or full URL'):'https://example.com/v1'" autocomplete="off"/>
    </div>
    <div v-if="p.kind==='ali'" class="subnote">{{say('北京地域可填业务空间 ID，其他地域请填完整兼容地址。','Use a Beijing workspace ID or your regional OpenAI compatible URL.')}}</div>
    <div v-if="changedAddress&&!isNew" class="subnote">{{say('地址已更改，请重新设置密钥并选择模型。','Address changed. Set up the key and select models again.')}}</div>
    <div v-if="custom" class="line"><label for="p-protocol">{{say('思考协议','Reasoning')}}</label>
     <select v-model="p.format" class="input" id="p-protocol">
      <option value="generic">{{say('通用 · 跟随平台默认','Generic · Provider default')}}</option>
      <option value="effort">OpenAI · reasoning_effort</option>
      <option value="router">OpenRouter · reasoning.effort</option>
      <option value="deep">DeepSeek · thinking</option>
      <option value="ali">Qwen · enable_thinking</option>
     </select>
    </div>
    <div class="line"><label for="p-secret">{{say('API 密钥','API key')}}</label>
     <div class="inline grow">
      <template v-if="saved&&!editing&&!empty">
       <span class="saved-key grow"><el-icon><Lock/></el-icon>{{p.auth==='legacy'?say('沿用旧配置','Legacy key'):savedLabel}}</span>
       <button class="text-btn" data-testid="replace" @click="editing=true">{{say('更换','Replace')}}</button>
      </template>
      <template v-else-if="!empty">
       <input class="input" id="p-secret" v-model="secret" :type="reveal?'text':'password'" spellcheck="false" autocomplete="new-password" :placeholder="keyHint"/>
       <button class="icon-btn" :aria-label="say('显示或隐藏密钥','Show or hide key')" @click="reveal=!reveal"><el-icon><component :is="reveal?Hide:View"/></el-icon></button>
       <button v-if="saved" class="text-btn" @click="editing=false;secret='';reveal=false">{{say('撤销','Undo')}}</button>
      </template>
      <label v-if="custom&&!saved" class="anon"><input type="checkbox" v-model="empty" @change="secret=''"/>{{say('免密钥','No key')}}</label>
     </div>
    </div>
    <div class="line">
     <span>{{say('切换列表','Switcher')}}</span>
     <div class="inline grow"><span class="grow muted">{{say('已选','Selected')}} {{p.selected.length}} {{say('个模型','')}}</span>
      <button class="text-btn" data-testid="edit-list" @click="catalog=true">{{say('管理模型','Manage models')}}<el-icon><ArrowRight/></el-icon></button>
     </div>
    </div>
    <div v-if="models.length" class="line"><label for="use-model">{{say('使用模型','Model')}}</label>
     <select v-model="chosen" class="input" id="use-model"><option v-for="m in models" :key="m.id" :value="m.id">{{display(m)}}</option></select>
    </div>
    <div v-else class="subnote">{{say('请先在「管理模型」中勾选模型，或手动添加 ID。','Choose models or enter an ID in Manage models.')}}</div>
    <div class="line"><label for="p-test">{{say('测试消息','Test prompt')}}</label><input class="input" v-model="testInput" id="p-test" @keydown.enter="!composing($event)&&testConnection()"/></div>
   </fieldset>
   <div v-if="result" class="test-output" :class="{failed}" role="status">{{result}}</div>
  </div>
  <div class="actions">
   <button class="action" :disabled="disabled||!canUse||!testInput.trim()" data-testid="test" @click="testConnection"><el-icon v-if="testRunning" class="is-loading"><Refresh/></el-icon>{{say('测试连接','Test')}}</button>
   <span class="grow"></span>
   <button class="action" :disabled="disabled||!ready||mustActivate" data-testid="save-only" @click="save(false)">{{say('仅保存','Save')}}</button>
   <button class="action primary" data-testid="save-use" :disabled="disabled||!canUse" @click="save(true)">{{say('保存并使用','Save & use')}}</button>
  </div>
 </div>
</template>
