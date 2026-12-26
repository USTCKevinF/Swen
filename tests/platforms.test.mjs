import {build} from 'esbuild'
import assert from 'node:assert/strict'
import {test} from 'node:test'
const {outputFiles}=await build({stdin:{contents:"export * from './src/utils/platforms.ts';export {configFor,activeConfig,optionsFor} from './src/utils/chat.ts'",resolveDir:process.cwd()},bundle:true,write:false,platform:'node',format:'esm',target:'es2021'})
const api=await import('data:text/javascript;base64,'+Buffer.from(outputFiles[0].contents).toString('base64'))
const {configFor,optionsFor,mergeCatalog,capabilities,thinkingOptions,visible,FLASH,LITE,HELIUM,OPENROUTER}=api
const router=()=>({kind:'router',format:'router',id:'router',name:'OpenRouter',url:OPENROUTER,models:[{id:FLASH,name:'Flash',turns:10},{id:LITE,name:'Lite',thinking:true,level:'high'},{id:HELIUM,name:'Helium'}],auth:'test-reference',selected:[LITE,FLASH],extras:''})
test('refresh preserves manual models, order, missing selections and hidden preferences',()=>{
 const p=router()
 p.models.push({id:'personal',manual:true,name:'Manual'})
 p.selected=[FLASH]
 mergeCatalog(p,[{id:FLASH,name:'Flash',reasoning:{supported_efforts:['max','high','low','none']}},{id:FLASH},{id:'new'}])
 assert.equal(p.models.filter(m=>m.id===FLASH).length,1)
 assert.deepEqual(p.selected,[FLASH])
 assert.deepEqual(visible({providers:[p]})[0].models.map(m=>m.id),[FLASH])
 assert.equal(p.models.find(m=>m.id===LITE).level,'high')
 assert.ok(p.models.find(m=>m.id==='personal').manual)
 p.selected=[LITE,FLASH]
 mergeCatalog(p,[{id:'new'}])
 assert.deepEqual(visible({providers:[p]})[0].models.map(m=>m.id),[LITE,FLASH])
 assert.equal(configFor(p,FLASH).maxContextLength,10)
 assert.deepEqual(visible({providers:[p]},'new'),[])
})
test('same model on different platforms keeps settings isolated',()=>{
 const a=router(),b={...router(),kind:'custom',id:'custom-local',format:'generic',auth:'anonymous',name:'Local',url:'http://localhost:8000/v1'}
 assert.equal(visible({providers:[a,b]},'local').length,1)
 assert.deepEqual(optionsFor(configFor(b,LITE)),{})
 assert.equal(optionsFor(configFor(a,LITE)).reasoning.effort,'high')
 assert.equal(optionsFor(configFor(a,FLASH)).reasoning.effort,'none')
 assert.equal(optionsFor(configFor(a,HELIUM)).reasoning.effort,'minimal')
 b.selected=[]
 assert.equal(visible({providers:[a,b]}).length,1)
 a.auth=''
 assert.equal(visible({providers:[a,b]}).length,0)
})
test('filter unsupported efforts, mandatory thinking and unknown models',()=>{
 const p=router()
 mergeCatalog(p,[{id:'locked',reasoning:{supported_efforts:['high','low','none'],mandatory:true}},{id:'unknown'}])
 const m=p.models[0]
 m.level='max';m.thinking=false
 assert.equal(capabilities(p,m).required,true)
 assert.deepEqual(thinkingOptions(p,m),{reasoning:{effort:'low'}})
 assert.deepEqual(thinkingOptions(p,p.models[1]),{})
})
test('DeepSeek and Qwen use independent formats',()=>{
 const p={...router(),kind:'deep',format:'deep'}
 mergeCatalog(p,[{id:'deepseek-flash',effort:{supported_levels:['low','high','max']}}])
 assert.deepEqual(thinkingOptions(p,p.models[0]),{thinking:{type:'disabled'}})
 const m={...p.models[0],thinking:true,level:'max'}
 assert.deepEqual(thinkingOptions(p,m),{thinking:{type:'enabled'},reasoning_effort:'max'})
 assert.deepEqual(thinkingOptions({kind:'ali',format:'ali'},{id:'qwen4-max',thinking:true,level:'high'}),{enable_thinking:true,reasoning_effort:'high'})
})
