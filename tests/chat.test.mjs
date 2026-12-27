// Run after npm ci, via node --test tests/chat.test.mjs
import { build } from 'esbuild'
import assert from 'node:assert/strict'
import { test } from 'node:test'
const {outputFiles}=await build({
  entryPoints:['src/utils/chat.ts'], bundle:true, write:false,
  platform:'node',format:'esm',target:'es2021',
})
const mod=await import('data:text/javascript;base64,' + Buffer.from(outputFiles[0].contents).toString('base64'))
const {context,optionsFor,FLASH,OPENROUTER}=mod
const system={role:'system',content:'中文'}
const pair=[{role:'user',content:'q'},{role:'assistant',content:'a'}]
const current={role:'user',content:'新问题'}
const api={model:FLASH,baseURL:OPENROUTER+'/',extras:'',lowLatency:true}
test('respects model-specific reasoning and custom endpoints',()=>{
  assert.equal(optionsFor(api).reasoning.effort,'none')
  assert.equal(optionsFor({...api,model:'google/gemini-helium'}).reasoning.effort,'minimal')
  assert.equal(optionsFor({...api,model:'unknown'}).reasoning,undefined)
  for (const baseURL of ['http://localhost:8080/v1','https://example.org','https://openrouter.ai.example/api/v1']){
    assert.deepEqual(optionsFor({...api,baseURL}),{})
  }
  assert.deepEqual(optionsFor({...api,lowLatency:false}),{})
  assert.equal(optionsFor({...api,extras:'{"temperature":0.25}'}).temperature,.25)
  assert.throws(()=>optionsFor({...api,extras:'{"stream":false}'}))
  assert.throws(()=>optionsFor({...api,extras:'[]'}))
})
test('only complete recent Q/A pairs, no phantom first user, current input is never truncated',()=>{
  assert.deepEqual(context([...pair,...pair,current],1,500),[...pair,current])
  assert.deepEqual(context([system,...pair,...pair,current],1,500),[system,...pair,current])
  assert.deepEqual(context([system,...pair,current],3,1),[system,current])
  assert.deepEqual(context([system,...pair,current],3,1000),[system,...pair,current])
  const long={...current,content:'abc'.repeat(20000)}
  assert.deepEqual(context([system,...pair,long],10,1000),[system,long])
})

test('long selection keeps its summary and excerpts for follow-up, even with recent turns',()=>{
  const selection={role:'user',content:'开头'+'文'.repeat(6200)+'结尾'}
  const summary={role:'assistant',content:'这是原文摘要'}
  const messages=context([system,selection,summary,...pair,current],6,6144)
  assert.equal(messages.length,6)
  assert.match(messages[1].content,/^开头.*\n.*省略.*\n.*结尾$/)
  assert.deepEqual(messages.slice(2),[summary,...pair,current])
  assert.ok(messages.reduce((n,m)=>n+m.content.length+5,0)<=6144)
  assert.equal(selection.content.length,6204)
  const largeAnswer={...summary,content:'😀'.repeat(1000)}
  const shortened=context([system,selection,largeAnswer,current],1,300)
  assert.equal(shortened.length,4)
  for(const m of shortened)assert.doesNotThrow(()=>encodeURIComponent(m.content))
})

test('Tauri channel frees callbacks on terminal packet, early rejection and cancellation',async()=>{
  let id=0,channel
  const key=()=>'_'+channel.id
  globalThis.window={__TAURI_INTERNALS__:{
    transformCallback(callback){window['_'+(++id)]=callback;return id},
    async invoke(cmd,args){
      if(cmd==='cancel_stream')return
      channel=args.onEvent
      if(args.prompt.model==='invalid')throw Error('denied')
    },
  }}
  const cfg={...mod.defaults,...api}
  const text=[]
  const run=(options={})=>mod.request({...cfg,...options},[current],s=>text.push(s))
  await assert.rejects(run({extras:'bad'}).result,/JSON/)
  assert.equal(id,0)
  await assert.rejects(run({model:'invalid'}).result,/denied/)
  assert.equal(window[key()],undefined)
  const success=run()
  await new Promise(r=>setImmediate(r))
  const send=(id,message)=>window[key()]({id,message})
  send(2,{metrics:{chars:2}})
  send(1,{text:'乙'})
  send(0,{text:'甲'})
  assert.equal((await success.result).chars,2)
  assert.deepEqual(text,['甲','乙'])
  assert.equal(window[key()],undefined)
  const failure=run()
  send(0,{error:'offline'})
  await assert.rejects(failure.result,/offline/)
  assert.equal(window[key()],undefined)
  const aborted=run()
  aborted.cancel()
  await assert.rejects(aborted.result,/取消/)
  send(0,{text:'late'})
  send(1,{error:'cancelled'})
  assert.deepEqual(text,['甲','乙'])
  assert.equal(window[key()],undefined)
  delete globalThis.window
})

test('pictures only go on the last message of an explicitly enabled model',()=>{
  const images=['data:image/png;base64,YQ==','data:image/jpeg;base64,Yg==']
  const history=[system,...pair,current]
  const cfg={...api,vision:true}
  assert.equal(mod.wireMessages(cfg,history,[]),history)
  for (const vision of [false,undefined]) {
    assert.throws(()=>mod.wireMessages({...cfg,vision},history,images),/选择支持图片/)
  }
  assert.throws(()=>mod.wireMessages(cfg,history,['https://example.org/img']),/格式/)
  assert.throws(()=>mod.wireMessages(cfg,history,Array(5).fill(images[0])),/数量/)
  const result=mod.wireMessages(cfg,history,images)
  assert.deepEqual(result.slice(0,-1),history.slice(0,-1))
  assert.deepEqual(result.at(-1).content,[{type:'text',text:'新问题'},
    ...images.map(url=>({type:'image_url',image_url:{url}}))])
  assert.equal(history.at(-1).content,'新问题')
})
