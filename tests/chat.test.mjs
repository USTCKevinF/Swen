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
