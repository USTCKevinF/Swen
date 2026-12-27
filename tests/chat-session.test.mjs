// Exercise the real Vue setup scripts with a synthetic WebView, no network or app data.
import {readFileSync} from 'node:fs'
import {test} from 'node:test'
import assert from 'node:assert/strict'
import {transformSync} from 'esbuild'
import * as vue from 'vue'

const load=(path,mocks)=>compile(readFileSync('src/'+path+'.ts','utf8'),mocks)
const idle=()=>new Promise(r=>setImmediate(r))
const script=name=>readFileSync('src/'+name+'.vue','utf8').split('<script setup lang="ts">')[1].split('</script>')[0]
function compile(source,mocks){
  const module={exports:{}}
  const {code}=transformSync(source,{loader:'ts',format:'cjs',target:'es2021'})
  new Function('module','exports','require',code)(module,module.exports,key=>mocks[key]??{})
  return module.exports
}

test('blur preserves streams and drafts, history snapshots are isolated and partial output remains usable',async()=>{
  const mounted=[],events={},provided={},requests=[],writes=[],notices=[]
  let model='demo',input=null,hidden=0,cancels=0,allowInsert,fail=false
  const firstInsert=new Promise(r=>{allowInsert=r})
  const viewport={
    clientHeight:100,scrollHeight:200,scrollTop:0,
    addEventListener(k,fn){events[k]=fn},
  }
  const win={
    onFocusChanged:fn=>{events.focus=fn},onMoved:()=>{},onCloseRequested:fn=>{events.close=fn},
    hide:async()=>{hidden++},isVisible:async()=>true
  }
  const mocks={
    vue:{...vue,provide:(k,v)=>{provided[k]=v},inject:k=>provided[k],onMounted:f=>mounted.push(f),onUnmounted:()=>{}},
    'vue-i18n':{useI18n:()=>({locale:vue.ref('zh'),t:s=>s})},
    'element-plus':{ElMessage:{warning:s=>notices.push(s)}},
    '@tauri-apps/api/window':{getCurrentWindow:()=>win},
    '@tauri-apps/api/event':{listen:async(k,fn)=>{events[k]=fn}},
    '@tauri-apps/api/core':{
      Channel:class {},
      async invoke(cmd,args){
        if(cmd==='load_active_profile')return {active:'p',model,providers:[{
          id:'p',url:'http://localhost:0',format:'generic',kind:'custom',auth:'anonymous',
          extras:'',selected:[model],models:[{id:model, input_modalities:model==='vision'?['text','image']:['text']}]
        }]}
        if(cmd==='receive_stream')requests.push(args)
        if(cmd==='cancel_stream')cancels++
        if(cmd==='take_input'){const data=input;input=null;return data}
      }
    },
    '@tauri-apps/plugin-sql':{__esModule:true,default:{load:async()=>({
      async execute(sql,values){
        if(sql.startsWith('CREATE'))return
        if(fail)throw Error('disk error')
        writes.push({sql,values})
        if(writes.length===1)await firstInsert
        return {lastInsertId:41,rowsAffected:1}
      },
      async select(){throw Error('read error')}
    })}}
  }
  mocks['./images']=mocks['../utils/images']={...load('utils/images',mocks)}
  mocks['../utils/images'].prepareImage=async (file,hd,id)=>({
    id, file, name:file.name, url:'thumb', full:'data:image/png;base64,'+file.name
  })
  mocks['../../composables/useChatImages']=load('composables/useChatImages',mocks)
  mocks['./platforms']=load('utils/platforms',mocks)
  mocks['../utils/chat']=load('utils/chat',mocks)
  mocks['../utils/prompts']=load('utils/prompts',mocks)
  mocks['./database']=load('utils/database',mocks)
  mocks['../utils/chat-history']=load('utils/chat-history',mocks)
  mocks['./useChatDisplay']=load('composables/useChatDisplay',mocks)
  mocks['../../composables/useChatSession']=load('composables/useChatSession',mocks)
  globalThis.window=globalThis
  globalThis.document={hidden:false,hasFocus:()=>true,querySelector:s=>s.includes('overflow-y-auto')?viewport:null}
  globalThis.ResizeObserver=class {constructor(fn){events.resize=fn}observe(){}}
  globalThis.requestAnimationFrame=fn=>setTimeout(fn,16)
  globalThis.cancelAnimationFrame=clearTimeout
  const home=compile(script('views/home')+'\nexport {deepseekExplanationRef,messages}',mocks)
  globalThis.defineProps=()=>({get messages(){return home.messages.value}})
  globalThis.defineExpose=v=>{home.deepseekExplanationRef.value=v}
  const chat=compile(script('components/explain/DeepseekExplanation')+'\nexport {chatHistory,newQuestion,handleKeyDown,isLoading,pasteImages,images,carried,appendNext}',mocks)
  await Promise.all(mounted.map(f=>f()))
  const send=text=>{chat.newQuestion.value=text;chat.handleKeyDown({})}
  const last=()=>requests.at(-1)
  const emit=payload=>last().onEvent.onmessage(payload)
  const end=async()=>{emit({metrics:{}});await idle()}
  const blur=async()=>{events.focus({payload:false});await new Promise(r=>setTimeout(r,130))}
  send('Q1')
  emit({text:'A1'})
  await blur()
  assert.equal(hidden,1)
  assert.equal(cancels,0)
  assert.equal(chat.isLoading.value,true)
  events.focus({payload:true})
  events.resize()
  assert.equal(viewport.scrollTop,200)
  viewport.scrollTop=20
  events.scroll()
  events.focus({payload:true})
  assert.equal(viewport.scrollTop,20)
  viewport.scrollHeight=350
  events.resize()
  // A follow-up scroll was queued before the user moved up. It must be ignored.
  await new Promise(resolve=>requestAnimationFrame(resolve))
  assert.equal(viewport.scrollTop,20)
  viewport.scrollTop=250
  events.scroll()
  events.resize()
  events.resize()
  assert.equal(viewport.scrollTop,250)
  await new Promise(resolve=>requestAnimationFrame(resolve))
  assert.equal(viewport.scrollTop,350)
  viewport.scrollHeight=410
  await end()
  assert.equal(viewport.scrollTop,410)
  assert.equal(writes.length,1)
  chat.newQuestion.value='draft'
  await blur()
  assert.equal(chat.newQuestion.value,'draft')
  send('Q2')
  emit({text:'part'})
  emit({text:'ial'})
  emit({error:'offline'})
  await idle()
  assert.equal(writes.length,1)
  allowInsert()
  await idle()
  assert.match(writes[0].sql,/^INSERT/)
  assert.match(writes[1].sql,/^UPDATE/)
  assert.equal(writes[1].values[4],41)
  assert.match(writes[1].values[1],/partial.*\n\n> .*未完整/)
  send('继续')
  assert.equal(last().prompt.messages.at(-2).content,'partial')
  emit({text:'more'})
  const previous=last()
  model='another'
  await events['chat-config-saved']()
  previous.onEvent.onmessage({text:'obsolete'})
  previous.onEvent.onmessage({error:'cancelled'})
  await idle()
  assert.equal(cancels,1)
  assert.ok(writes[2].values[1].includes('more'))
  assert.equal(chat.chatHistory.value.length,0)
  input={requestId:1,payload:'字'.repeat(6200)}
  await events['input-ready']()
  await vue.nextTick()
  assert.match(last().prompt.messages[0].content,/总结/)
  emit({text:'要点'})
  await end()
  assert.match(writes[3].sql,/^INSERT/)
  send('第二点呢')
  assert.doesNotMatch(last().prompt.messages[0].content,/总结/)
  assert.equal(last().prompt.messages.at(-2).content,'要点')
  fail=true
  emit({text:'detail'})
  await end()
  assert.ok(notices.includes('历史记录保存失败'))
  await events.close({preventDefault(){}})
  assert.equal(chat.chatHistory.value.length,0)
  fail=false
  const archived=writes.length
  send('没有正文')
  emit({error:'offline'})
  await idle()
  assert.equal(chat.chatHistory.value[0].answer,'offline')
  assert.equal(writes.length,archived)
  send('问题')
  assert.deepEqual(last().prompt.messages.map(m=>m.role),['system','user'])
  emit({text:'截断'})
  emit({text:'的内容'})
  emit({metrics:{truncated:true}})
  await idle()
  assert.equal(writes.at(-1).values[0],'问题')
  assert.equal(writes.at(-1).values[1],'Q: 问题\n\nA: 截断的内容\n\n> 回答已达到输出上限')
  send('继续')
  assert.equal(last().prompt.messages.at(-2).content,'截断的内容')
  await end()
  assert.equal(writes.length,archived+1)
  await assert.rejects(mocks['./database'].getPaginatedChatHistory(1,10),/read error/)

  const paste = (...names) => chat.pasteImages({ preventDefault(){},
    clipboardData:{files:names.map(name=>({name,type:'image/png'}))} })
  const count = requests.length
  paste('AAA','BBB')
  paste('CCC')
  await idle()
  send('对比')
  assert.equal(requests.length, count)
  assert.equal(chat.newQuestion.value, '对比')
  assert.equal(chat.images.value.length, 3)
  model='vision'
  await events['chat-config-saved']()
  assert.equal(chat.images.value.length, 3)
  assert.equal(chat.newQuestion.value, '对比')
  assert.equal(requests.length, count)
  const parts = () => last().prompt.messages.at(-1).content
  const names = () => parts().slice(1).map(i=>i.image_url.url.split(',')[1])
  send('对比')
  assert.deepEqual(names(), ['AAA','BBB','CCC'])
  emit({error:'offline'})
  await idle()
  assert.equal(chat.newQuestion.value, '对比')
  assert.equal(chat.carried.value, false)
  send('')
  assert.ok(parts()[0].text)
  assert.deepEqual(names(), ['AAA','BBB','CCC'])
  emit({text:'看到了'})
  await end()
  assert.equal(chat.carried.value, true)
  send('第二张呢')
  assert.deepEqual(names(), ['AAA','BBB','CCC'])
  assert.ok(last().prompt.messages.slice(0,-1).every(m=>typeof m.content==='string'))
  emit({text:'第二张'})
  await end()
  assert.match(writes.at(-1).values[1], /图片 ×3/)
  assert.doesNotMatch(JSON.stringify(writes), /data:image|image_url/)
  chat.appendNext.value=true
  paste('DDD')
  await idle()
  paste('EEE')
  await idle()
  send('第四张')
  assert.deepEqual(names(), ['AAA','BBB','CCC','DDD'])
  emit({text:'第四张'})
  await end()
  paste('EEE')
  send('新图')
  await idle()
  assert.deepEqual(names(), ['EEE'])
  emit({text:'新图'})
  await end()
  const beforeSwitch = requests.length
  paste('FFF')
  send('仍在处理')
  model='another'
  await events['chat-config-saved']()
  await idle()
  assert.equal(requests.length,beforeSwitch)
  // Decoding completed before the new config was read. Keep only that unsent draft.
  assert.deepEqual(chat.images.value.map(i=>i.name), ['FFF'])
  assert.equal(chat.newQuestion.value,'仍在处理')
  assert.equal(chat.carried.value,false)
  paste('GGG')
  input={requestId:2,payload:'选中的文字'}
  await events['input-ready']()
  await idle()
  assert.equal(parts(),'选中的文字')
  assert.equal(chat.images.value.length, 0)
  await end()
  model='vision'
  await events['chat-config-saved']()
  paste('HHH')
  await idle()
  send('已发送')
  emit({text:'收到'})
  await end()
  assert.equal(chat.carried.value,true)
  model='another'
  await events['chat-config-saved']()
  assert.equal(chat.images.value.length,0)
})

test('first text is immediate, later fragments share a frame and finalization drains it', t => {
  const previous = { requestAnimationFrame: globalThis.requestAnimationFrame, cancelAnimationFrame: globalThis.cancelAnimationFrame }
  t.after(() => Object.assign(globalThis, previous))
  const frames = new Map()
  let nextId = 0, first = 0
  globalThis.requestAnimationFrame = fn => {
    frames.set(++nextId, fn)
    return nextId
  }
  globalThis.cancelAnimationFrame = id => frames.delete(id)
  const { createAnswerBuffer } = load('composables/useChatDisplay', { vue })
  const buffer = createAnswerBuffer(() => { first++ })
  buffer.append('  ')
  assert.equal(first, 0)
  buffer.append('开头')
  assert.equal(buffer.text.value, '  开头')
  assert.equal(frames.size, 0)
  buffer.append('，')
  buffer.append('结尾')
  assert.equal(frames.size, 1)
  assert.equal(buffer.text.value, '  开头')
  assert.equal(buffer.flush(), '  开头，结尾')
  assert.equal(buffer.flush(), '  开头，结尾')
  assert.equal(first, 1)
  assert.equal(frames.size, 0)
})

test('a pending or failed write cannot block or overwrite a new conversation', async () => {
  const writes = [], failures = []
  let rejectFirst
  const first = new Promise((_, reject) => { rejectFirst = reject })
  const { createHistoryWriter } = load('utils/chat-history', {
    './database': {
      async saveChatHistory(snapshot) {
        writes.push(snapshot)
        if (writes.length === 1) return first
        return snapshot.id ?? writes.length
      }
    }
  })
  const previous = createHistoryWriter(() => failures.push('previous'))
  const current = createHistoryWriter(() => failures.push('current'))
  previous('甲', '一', 'A')
  previous('乙', '二', 'A')
  current('新问题', '新回答', 'B')
  await idle()
  assert.deepEqual(writes.map(w => w.response), ['Q: 甲\n\nA: 一', 'Q: 新问题\n\nA: 新回答'])
  rejectFirst(Error('disk busy'))
  await idle()
  current('追问', '回答', 'B')
  previous('丙', '三', 'A')
  await idle()
  assert.deepEqual(failures, ['previous'])
  assert.deepEqual(writes.map(w => [w.content, w.model, w.id]), [
    ['甲', 'A', undefined], ['新问题', 'B', undefined], ['甲', 'A', undefined],
    ['新问题', 'B', 2], ['甲', 'A', 3]
  ])
  assert.equal(writes[2].response, 'Q: 甲\n\nA: 一\n\nQ: 乙\n\nA: 二')
  assert.equal(writes[3].response, 'Q: 新问题\n\nA: 新回答\n\nQ: 追问\n\nA: 回答')
})
