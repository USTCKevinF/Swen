import { Channel, invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { OPENROUTER, FLASH, HELIUM, LITE, root, readBook, thinkingOptions, type Provider, type Book } from './platforms'
export { OPENROUTER, FLASH, root }
export type Message = {role: 'user' | 'system' | 'assistant', content: string}
export type Metrics = {
  headerMs:number, firstMs:number, fortyMs:number|null, lastMs:number,
  chars:number, cps:number|null, completionTokens:number|null, reasoningTokens:number,
  provider:string|null, truncated:boolean, clientFirstMs?:number, clientFortyMs?:number
}
export const defaults = {
  baseURL: '', apiKey: '', model: '', maxContextLength: 6, lowLatency: true,
  extras: '', contextBudget:6144, providerId:'', auth:'', thinkingOptions:undefined as Record<string,unknown>|undefined
}
export type Config = typeof defaults
export function isRouter(c:Config){return root(c.baseURL)===OPENROUTER}
export function hasKey(c:Config){return Boolean(c.apiKey.trim() || c.auth)}
export function configFor(p:Provider,model:string,key=''):Config{
  const m=p.models.find(x=>x.id===model)
  if(!m)throw new Error('请先选择模型')
  return {...defaults,baseURL:root(p.url),model,apiKey:key.trim(),auth:p.auth,providerId:p.id,
    maxContextLength:m.turns||6,extras:p.extras,thinkingOptions:thinkingOptions(p,m)}
}
export function activeConfig(book:Book){
  const p=book.providers.find(x=>x.id===book.active)
  return p?.auth&&p.selected.includes(book.model)?configFor(p,book.model):{...defaults}
}
export async function loadConfig(){return activeConfig(await readBook())}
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
// Conservative, tokenizer-independent estimate. Never bisect an earlier Q/A pair.
function units(m:Message){return 5+Math.ceil(m.content.replace(/[\x00-\x7f]{1,3}/g,'a').length)}
export function context(history:Message[],turns:number,budget:number) {
  const system=history[0]?.role==='system'?history.slice(0,1):[]
  const current=history[history.length-1]
  if(!current || current.role!=='user') throw new Error('缺少当前问题')
  let remaining=budget-units(current)-(system[0]?units(system[0]):0)
  let start=history.length-1
  for(let k=0; k<turns && start>=system.length+2;k++){
    const [q,a]=history.slice(start-2,start)
    if(q.role!=='user'||a.role!=='assistant')break
    remaining-=units(q)+units(a)
    if(remaining<0)break
    start-=2
  }
  return [...system,...history.slice(start)]
}

type Event={text?:string,error?:string,metrics?:Metrics}
export function request(c:Config,messages:Message[],chunk:(text:string)=>void){
  const start=performance.now()
  const id=crypto.randomUUID()
  let active=true
  let rejectRequest:(e:Error)=>void
  const result=new Promise<Metrics>((resolve,reject)=>{
    rejectRequest=reject
    const url = root(c.baseURL) + '/chat/completions'
    if(!/^https?:\/\//i.test(url)||!c.model.trim())throw new Error('请先在设置中填写 API 地址和模型名称')
    const channel=new Channel<Event>()
    let first:number|undefined,forty:number|undefined,count=0
    channel.onmessage=(msg)=>{
      if(!active)return
      if(msg.error){active=false;reject(new Error(msg.error));return}
      if(msg.metrics){
        active=false
        resolve({...msg.metrics,clientFirstMs:first,clientFortyMs:forty})
      }else if(msg.text){
        count+=Array.from(msg.text.replace(/\s/g,'')).length
        if(count && first===undefined) first=Math.round(performance.now()-start)
        if(count>=40 && forty===undefined) forty=Math.round(performance.now()-start)
        chunk(msg.text)
      }
    }
    const prompt={...optionsFor(c),model:c.model.trim(),messages,stream:true}
    invoke('receive_stream',{id,url,providerId:c.providerId,apiKey:c.apiKey.trim(),prompt,onEvent:channel}).catch((e)=>{
      active=false;reject(new Error(String(e)))
    })
  })
  return {result,cancel(){
    if(!active)return
    active=false
    rejectRequest(new Error('请求已取消'))
    void invoke('cancel_stream',{id}).catch(()=>{})
  }}
}
