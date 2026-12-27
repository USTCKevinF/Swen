import { listen } from '@tauri-apps/api/event'
import { invoke } from '@tauri-apps/api/core'

export const OPENROUTER='https://openrouter.ai/api/v1'
export const FLASH='deepseek/deepseek-v4.1-flash'
export const HELIUM='google/gemini-helium'
export const LITE='google/gemini-3.1-flash-lite'
export const levels=['minimal','low','medium','high','xhigh','max']
export type Protocol='generic'|'router'|'deep'|'ali'|'effort'
export type Model={
  id:string, name:string, manual?:boolean, unavailable?:boolean,
  input_modalities?:string[], visionOverride?:boolean,
  levels?:string[], required?:boolean, defaultLevel?:string, switchable?:boolean,
  thinking?:boolean, level?:string, turns?:number
}
export type Provider={
  id:string, kind:'router'|'deep'|'ali'|'custom', name:string, url:string,
  format:Protocol, auth:string, selected:string[], models:Model[], last:string, extras:string, fetched:number
}
export type Book={providers:Provider[],active:string,model:string}
export type Remote={
  id:string, name?:string, input_modalities?:string[],
  reasoning?:{supported_efforts?:string[]|null,mandatory?:boolean,default_effort?:string},
  effort?:{supported_levels?:string[],default_level?:string}
}
export const root=(url:string)=>url.trim().replace(/\/+$/, '')
export const clone=<T>(v:T):T=>JSON.parse(JSON.stringify(v))
export function customProvider():Provider{
  return {id:'custom-'+crypto.randomUUID(),kind:'custom',format:'generic',url:'',auth:'',
    name:'',models:[],selected:[],last:'',extras:'',fetched:0}
}
export const providerName=(p:Provider,en:boolean)=>p.kind==='deep'?(en?'DeepSeek':'DeepSeek 官方'):
  p.kind==='ali'?(en?'Alibaba Cloud':'阿里云百炼'):p.name
const known:Record<string,string>={
  [FLASH]:'DeepSeek V4.1 Flash',[HELIUM]:'Gemini Helium',[LITE]:'Gemini 3.1 Flash Lite',
  'deepseek-flash':'DeepSeek Flash','deepseek-v4-pro':'DeepSeek V4 Pro',
  'qwen-plus':'Qwen Plus','qwen-flash':'Qwen Flash','qwen-max':'Qwen Max'
}
const fallback:Record<Provider['kind'],string[]>={
  router:[FLASH,LITE,HELIUM], deep:['deepseek-flash','deepseek-v4-pro'],
  ali:['qwen-plus','qwen-flash','qwen-max'],custom:[]
}
export function display(m:Model){return m.name===m.id && Object.hasOwnProperty.call(known,m.id)?known[m.id]:m.name||m.id}
export function seed(p:Provider){
  if(p.fetched)return
  for(const id of fallback[p.kind]){
    if(!p.models.some(m=>m.id===id))p.models.push({id,name:id})
  }
}
export function readBook(){return invoke<Book>('load_profiles')}
export function readActiveBook(){return invoke<Book>('load_active_profile')}
export function watchSelection(callback:(selection:Pick<Book,'active'|'model'>)=>void){
  return listen<Pick<Book,'active'|'model'>>('chat-config-saved',({payload})=>callback(payload))
}
export function composing(e:KeyboardEvent){return e.isComposing||e.keyCode===229}
export function selectedModels(p:Provider){
  const models=new Map(p.models.map(m=>[m.id,m]))
  return p.selected.map(id=>models.get(id)).filter((v):v is Model=>!!v)
}
export function selectedGroups(book:Book){
  return book.providers.filter(p=>!!p.auth&&p.selected.length).map(provider=>({provider,models:selectedModels(provider)}))
}
export function searchGroups(groups:ReturnType<typeof selectedGroups>,query:string){
  const words=query.toLowerCase().trim().split(/\s+/)
  return groups.map(({provider:p,models})=>({provider:p,models:models.filter(m=>{
    const s=[m.id,display(m),p.name,providerName(p,false),providerName(p,true)].join(' ').toLowerCase()
    return words.every(w=>s.includes(w))
  })})).filter(group=>group.models.length)
}
export function visible(book:Book,query=''){return searchGroups(selectedGroups(book),query)}
function defaultVision(p:Provider,m:Model):boolean|undefined{
  if(m.input_modalities?.length)return m.input_modalities.includes('image')
  // Older OpenRouter catalogs lack input modalities. Never infer other IDs or providers.
  if(p.kind==='router'&&root(p.url)===OPENROUTER&&(m.id===FLASH||m.id==='openai/gpt-6.3-astra'))return true
}
export function visionFor(p:Provider,m:Model):boolean|undefined{
  const known=defaultVision(p,m)
  if(p.kind!=='custom'&&known!==undefined)return known
  return m.visionOverride??known
}
export function canSetVision(p:Provider,m:Model){
  return p.kind==='custom'||defaultVision(p,m)===undefined
}
export function toggleVision(p:Provider,m:Model){
  if(!canSetVision(p,m))return
  const next=!visionFor(p,m)
  if(next===!!defaultVision(p,m))delete m.visionOverride
  else m.visionOverride=next
}
function remoteModel(r:Remote):Model{
  const m:Model={id:r.id,name:r.name?.trim()||r.id}
  const inputs=r.input_modalities
  if(Array.isArray(inputs)&&inputs.length&&inputs.every(v=>typeof v==='string'&&v.trim())){
    m.input_modalities=inputs.map(v=>v.trim().toLowerCase())
  }
  const rr=r.reasoning
  const available=rr?.supported_efforts===null?levels:rr?.supported_efforts??r.effort?.supported_levels
  if(rr||r.effort){
    m.required=!!rr?.mandatory
    m.switchable=!m.required
    m.levels=levels.filter(l=>available?.includes(l))
    m.defaultLevel=rr?.default_effort||r.effort?.default_level
  }
  return m
}
// Reserve space for user data within the native store's 10,000-row limit.
const maxModels=10000
function keepModel(m:Model,selected:Set<string>){
  return m.manual||selected.has(m.id)||m.turns||m.level||m.thinking!==undefined||m.visionOverride!==undefined
}
function fitCatalog(rows:Model[],selected:Set<string>){
  if(rows.length<=maxModels)return rows
  let available=maxModels
  for(const m of rows)if(keepModel(m,selected))available--
  return rows.filter(m=>keepModel(m,selected)||available-- > 0)
}
export function addManual(p:Provider,id:string){
  const existing=p.models.find(m=>m.id===id)
  if(existing)existing.manual=true
  else {
    const rows=fitCatalog([...p.models,{id,name:id,manual:true}],new Set(p.selected))
    if(rows.length>maxModels)return false
    p.models=rows
  }
  if(!p.selected.includes(id))p.selected.push(id)
  return true
}
// Catalog freshness must never decide membership or replace per-model preferences.
export function mergeCatalog(p:Provider,rows:Remote[]){
  const before=new Map(p.models.map(m=>[m.id,m]))
  const next:Model[]=[]
  const seen=new Set<string>()
  for(const r of rows){
    if(!r.id||seen.has(r.id))continue
    seen.add(r.id)
    const old=before.get(r.id)
    // Only user-owned fields survive a refresh. Missing capability fields
    // must mean the same thing here as on a fresh install.
    const fresh=remoteModel(r)
    if(old){
      if(old.manual)fresh.manual=true
      if(old.thinking!==undefined)fresh.thinking=old.thinking
      if(old.level!==undefined)fresh.level=old.level
      if(old.turns!==undefined)fresh.turns=old.turns
      if(old.visionOverride!==undefined)fresh.visionOverride=old.visionOverride
    }
    next.push(fresh)
  }
  const selected=new Set(p.selected)
  for(const m of p.models){
    if(!seen.has(m.id)&&keepModel(m,selected)){
      next.push({...m,unavailable:!m.manual})
    }
  }
  p.models=fitCatalog(next,selected)
  p.fetched=Date.now()
}
export function capabilities(p:Pick<Provider,'format'|'kind'>,m:Model){
  const id=m.id
  let allowed:string[]=[],required=false,toggle=false
  if(p.format==='router'){
    if(m.levels!==undefined){
      allowed=m.levels;required=!!m.required;toggle=!!m.switchable
    }else if(id===HELIUM){allowed=['minimal','low','medium','high','xhigh'];required=true}
    else if(id===FLASH||id===FLASH+'-1214'||id==='deepseek/deepseek-v4-pro'){allowed=['low','high','max'];toggle=true}
    else if(id===LITE){allowed=['minimal','low','medium','high'];toggle=true}
    else if(p.kind==='custom'){toggle=true;allowed=['low','medium','high']}
  }else if(p.format==='deep'){
    if(m.levels?.length||/^deepseek-(v4(-|\.1-)|flash)/.test(id)||p.kind==='custom'){
      allowed=m.levels?.length?m.levels:['low','high','max'];toggle=true
    }
  }else if(p.format==='ali'){
    toggle=p.kind==='custom'||/^qwen(?:4|3\.[5678]|-plus|-flash|-max)/i.test(id)
    if(/^qwen4-/i.test(id))allowed=['low','high','xhigh']
    if(/^qwen3\.8-/i.test(id))allowed=['low','medium','xhigh']
    if(/(?:-instruct|-non-thinking)/i.test(id)){toggle=false;allowed=[]}
  }else if(p.format==='effort'){toggle=true;allowed=m.levels?.length?m.levels:['low','medium','high']}
  const on=required||(toggle&&!!m.thinking)
  const level=allowed.includes(m.level||'')?m.level!:allowed[0]||''
  return {supported:required||toggle,required,on,allowed,level}
}
export function thinkingOptions(p:Pick<Provider,'format'|'kind'>,m:Model):Record<string,unknown>{
  const c=capabilities(p,m)
  if(!c.supported)return {}
  if(p.format==='router'){
    if(!c.on)return {reasoning:{effort:'none'}}
    return {reasoning:c.level?{effort:c.level}:{enabled:true}}
  }
  const effort=c.on&&c.level?{reasoning_effort:c.level}:{}
  if(p.format==='deep')return {thinking:{type:c.on?'enabled':'disabled'},...effort}
  if(p.format==='ali')return {enable_thinking:c.on,...effort}
  return {reasoning_effort:c.on?c.level:'none'}
}
