import { Channel, invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { OPENROUTER, FLASH, HELIUM, LITE, root, readActiveBook, thinkingOptions, visionFor, display, providerName, type Provider, type Book } from './platforms'
import { MAX_IMAGES } from './images'
export { OPENROUTER, FLASH, root }
export type Message = {role: 'user' | 'system' | 'assistant', content: string}
export type Metrics = {
  headerMs:number, firstMs:number, fortyMs:number|null, lastMs:number,
  chars:number, cps:number|null, completionTokens:number|null, reasoningTokens:number,
  provider:string|null, truncated:boolean, clientFirstMs?:number, clientFortyMs?:number
}
export const defaults = {
  target: '', vision:undefined as boolean|undefined, baseURL: '', apiKey: '', model: '', maxContextLength: 6, lowLatency: true,
  extras: '', contextBudget:6144, providerId:'', auth:'', thinkingOptions:undefined as Record<string,unknown>|undefined
}
export type Config = typeof defaults
export function isRouter(c:Config){return root(c.baseURL)===OPENROUTER}
export function hasKey(c:Config){return Boolean(c.apiKey.trim() || c.auth)}
export function configFor(p:Provider,model:string,key=''):Config{
  const m=p.models.find(x=>x.id===model)
  if(!m)throw new Error('请先选择模型')
  return {...defaults,baseURL:root(p.url),model,apiKey:key.trim(),auth:p.auth,providerId:p.id,
    target:[providerName(p,false)||p.id,display(m)].join(' · '),vision:visionFor(p,m),
    maxContextLength:m.turns||6,extras:p.extras,thinkingOptions:thinkingOptions(p,m)}
}
export function activeConfig(book:Book){
  const p=book.providers.find(x=>x.id===book.active)
  return p?.auth&&p.selected.includes(book.model)?configFor(p,book.model):{...defaults}
}
export async function loadConfig(){return activeConfig(await readActiveBook())}
export function watchConfig(callback:()=>void){return listen('chat-config-saved', callback)}

export function parseExtras(s:string):Record<string,unknown>{
  if(!s.trim()) return {}
  let params
  try { params=JSON.parse(s) } catch {throw new Error('附加参数需要合法的 JSON 对象')}
  if(!params || typeof params!=='object' || Array.isArray(params)) throw new Error('附加参数必须是 JSON 对象')
  for(const key of ['model','messages','stream','__proto__','constructor','prototype','api_key','authorization']){
    if(Object.hasOwnProperty.call(params,key)) throw new Error('请勿在附加参数中指定 '+key)
  }
  return params
}
export function optionsFor(c:Config){
  const auto: Record<string,unknown>={}
  if(isRouter(c) && c.lowLatency && [FLASH,FLASH+'-1214',HELIUM,LITE].includes(c.model.trim())){
    auto.provider={sort:'latency',preferred_min_throughput:150}
    if(['google/gemini-3.1-flash-lite',FLASH,FLASH+'-1214'].includes(c.model.trim())) auto.reasoning={effort:'none'}
    if(c.model.trim()==='google/gemini-helium') auto.reasoning={effort:'minimal'}
  }
  if(c.thinkingOptions!==undefined)delete auto.reasoning
  return {...auto,...parseExtras(c.extras),...c.thinkingOptions}
}
// Preserve turns as pairs. For large selections keep the assistant's summary
// and part of the source rather than silently dropping all prior context.
function units(m:Message){return 5+Math.ceil(m.content.replace(/[\x00-\x7f]{1,3}/g,'a').length)}
function excerpt(message:Message,limit:number):Message{
  if(units(message)<=limit)return message
  const marker='\n[…中间内容已省略…]\n'
  const n=Math.floor((limit-5-marker.length)/2)
  // Avoid splitting UTF-16 pairs at either edge.
  const head=message.content.slice(0,n).replace(/[\uD800-\uDBFF]$/,'')
  const tail=message.content.slice(-n).replace(/^[\uDC00-\uDFFF]/,'')
  return {...message,content:head+marker+tail}
}
export function context(history:Message[],turns:number,budget:number) {
  const system=history[0]?.role==='system'?history.slice(0,1):[]
  const current=history[history.length-1]
  if(!current || current.role!=='user') throw new Error('缺少当前问题')
  let remaining=budget-units(current)-(system[0]?units(system[0]):0)
  let start=history.length-1
  for(let k=0; k<turns && start>=system.length+2;k++){
    const [q,a]=history.slice(start-2,start)
    if(q.role!=='user'||a.role!=='assistant')break
    const cost=units(q)+units(a)
    if(cost>remaining){
      if(remaining<128)break
      const answer=excerpt(a,remaining-Math.min(64,units(q)))
      const question=excerpt(q,remaining-units(answer))
      return [...system,question,answer,...history.slice(start)]
    }
    remaining-=cost
    start-=2
  }
  return [...system,...history.slice(start)]
}

type Event={text?:string,error?:string,metrics?:Metrics}
// Tauri 2.2 + JS 2.3 register a non-once window callback for each Channel.
// A successful invoke can finish *before* the final FIFO packet is delivered.
const noop=()=>{}
function release(channel:Channel<Event>){
  channel.onmessage=noop
  const internals=(window as Window & {__TAURI_INTERNALS__?:{unregisterCallback?:(id:number)=>void}}).__TAURI_INTERNALS__
  if(internals?.unregisterCallback)internals.unregisterCallback(channel.id)
  else Reflect.deleteProperty(window,'_'+channel.id)
}
// Only expand the current user message, after text context trimming.
export function wireMessages(c:Config, messages:Message[], images:readonly string[]){
  if (!images.length) return messages
  if (c.vision !== true) throw new Error('请先选择支持图片的模型')
  const last = messages[messages.length - 1]
  if (last?.role !== 'user' || images.length > MAX_IMAGES ||
    images.some(url => !/^data:image\/(?:png|jpeg);base64,[A-Za-z0-9+/]/.test(url))) {
    throw new Error('请检查图片数量或格式')
  }
  return [...messages.slice(0,-1),{role:'user',content:[
    {type:'text',text:last.content},
    ...images.map(url=>({type:'image_url', image_url:{url}}))
  ]}]
}
export function request(c:Config,messages:Message[],chunk:(text:string)=>void,images:readonly string[]=[]){
  const start=performance.now()
  const id=crypto.randomUUID()
  let cancel=noop
  const result=new Promise<Metrics>((resolve,reject)=>{
    const url=root(c.baseURL)+'/chat/completions'
    let prompt
    try{
      if(!/^https?:\/\//i.test(url)||!c.model.trim())throw new Error('请先在设置中填写 API 地址和模型名称')
      prompt={...optionsFor(c),model:c.model.trim(),messages:wireMessages(c,messages,images),stream:true}
    }catch(error){
      chunk=noop
      reject(error)
      return
    }
    const channel=new Channel<Event>()
    let first:number|undefined,forty:number|undefined,count=0
    let closed=false
    let cancelled=false
    let timeout:ReturnType<typeof setTimeout>|undefined
    function close(){
      if(closed)return
      closed=true
      chunk=noop
      clearTimeout(timeout)
      release(channel)
    }
    channel.onmessage=(msg)=>{
      if(closed)return
      if(msg.error!==undefined || msg.metrics){
        close()
        if(msg.metrics)resolve({...msg.metrics,clientFirstMs:first,clientFortyMs:forty})
        else reject(new Error(msg.error))
      }else if(!cancelled && msg.text){
        if(forty===undefined){
          count+=Array.from(msg.text.replace(/\s/g,'')).length
          if(count && first===undefined)first=Math.round(performance.now()-start)
          if(count>=40)forty=Math.round(performance.now()-start)
        }
        chunk(msg.text)
      }
    }
    cancel=()=>{
      if(closed || cancelled)return
      cancelled=true
      reject(new Error('请求已取消'))
      // The native side still emits a final error. Drain in-flight packets
      // without touching the component or retaining its rendering callback.
      chunk=noop
      void invoke('cancel_stream',{id}).catch(()=>{})
    }
    invoke('receive_stream',{id,url,providerId:c.providerId,apiKey:c.apiKey.trim(),prompt,onEvent:channel})
      .then(()=>{
        if(closed)return
        timeout=setTimeout(()=>{
          close()
          reject(new Error('回答未完整接收'))
        },5000)
      },e=>{close();reject(new Error(String(e)))})
  })
  return {result,cancel}
}
