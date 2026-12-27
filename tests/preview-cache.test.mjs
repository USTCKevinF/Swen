import {build} from 'esbuild'
import {test} from 'node:test'
import assert from 'node:assert/strict'

const {outputFiles}=await build({entryPoints:['src/utils/preview-cache.ts'],bundle:true,
  write:false,format:'esm',target:'es2021'})
const {previewCache}=await import('data:text/javascript;base64,'+
  Buffer.from(outputFiles[0].contents).toString('base64'))

test('reuse HTML only when input, renderer and options match',()=>{
  const blocks=previewCache()
  let calls=0
  const render=(kind,options,text)=>blocks.render(kind,options,text,()=>String(++calls))
  assert.equal(render('code','js','x'),'1')
  assert.equal(render('code','js','x'),'1')
  assert.equal(render('code','js','xy'),'2')
  assert.equal(render('code','python','x'),'3')
  assert.equal(render('auto','','x'),'4')
  assert.equal(render('math','inline','x'),'5')
  assert.equal(render('math','block','x'),'6')
  assert.equal(render('code','js','x'),'1')
  blocks.clear()
  assert.equal(render('code','js','x'),'7')
})

test('bounded by both size and LRU count, oversized results and errors are never retained',()=>{
  const blocks=previewCache(100,2)
  let calls=0
  const lookup=(id,n=12)=>blocks.render('code','js',id,()=>{calls++;return 'a'.repeat(n)})
  lookup('a');lookup('b');lookup('a');lookup('c');lookup('b')
  assert.equal(calls,4)
  lookup('d',72);lookup('b')
  assert.equal(calls,6)
  lookup('too big',101);lookup('too big',101)
  assert.equal(calls,8)
  assert.throws(()=>blocks.render('code','js','error',()=>{throw Error('test')}))
  lookup('error')
  assert.equal(calls,9)
})
