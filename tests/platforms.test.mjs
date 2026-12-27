import {build} from 'esbuild'
import assert from 'node:assert/strict'
import {test} from 'node:test'
const {outputFiles}=await build({stdin:{contents:"export * from './src/utils/platforms.ts';export {configFor,activeConfig,optionsFor} from './src/utils/chat.ts'",resolveDir:process.cwd()},bundle:true,write:false,platform:'node',format:'esm',target:'es2021'})
const api=await import('data:text/javascript;base64,'+Buffer.from(outputFiles[0].contents).toString('base64'))
const {configFor,optionsFor,mergeCatalog,capabilities,thinkingOptions,visible,visionFor,canSetVision,toggleVision,FLASH,LITE,HELIUM,OPENROUTER}=api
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
test('legacy vision fallback is restricted to two exact IDs at OpenRouter',()=>{
 const p=router()
 for(const id of [FLASH,'openai/gpt-6.3-astra']){
  assert.equal(visionFor(p,{id}),true)
  assert.equal(visionFor({...p,kind:'custom'},{id}),undefined)
  assert.equal(visionFor({...p,url:'https://example.org'},{id}),undefined)
 }
 for(const id of [LITE,HELIUM,FLASH+'-1214','other/vision'])assert.equal(visionFor(p,{id}),undefined)
})
test('catalog image inputs distinguish supported, text only and unknown, and refresh cleanly',()=>{
 const p=router()
 mergeCatalog(p,[{id:FLASH,input_modalities:['text']},{id:'yes',input_modalities:['text','image']},
  {id:'other'},{id:'empty',input_modalities:[]},{id:'bad',input_modalities:['text',null]}])
 assert.deepEqual(p.models.slice(0,5).map(m=>visionFor(p,m)),[false,true,undefined,undefined,undefined])
 assert.equal(canSetVision(p,p.models[0]),false)
 toggleVision(p,p.models[0])
 assert.equal(visionFor(p,p.models[0]),false)
 mergeCatalog(p,[{id:'yes'}])
 assert.equal(visionFor(p,p.models[0]),undefined)
})
test('manual image support persists independently per model across refresh and can be reset',()=>{
 const p=router()
 mergeCatalog(p,[{id:'unknown'},{id:'other'}])
 toggleVision(p,p.models[0])
 assert.equal(visionFor(p,p.models[0]),true)
 assert.equal(visionFor(p,p.models[1]),undefined)
 mergeCatalog(p,[{id:'other'}])
 assert.equal(visionFor(p,p.models.find(m=>m.id==='unknown')),true)
 mergeCatalog(p,[{id:'unknown'}])
 assert.equal(visionFor(p,p.models[0]),true)
 toggleVision(p,p.models[0])
 assert.equal(visionFor(p,p.models[0]),undefined)
})
test('custom providers can override either catalog default and keep false on refresh',()=>{
 const p={...router(),kind:'custom',url:'https://example.org'}
 const rows=[{id:'a',input_modalities:['text']},{id:'b',input_modalities:['text','image']}]
 mergeCatalog(p,rows)
 for(const m of p.models.slice(0,2))toggleVision(p,m)
 mergeCatalog(p,rows)
 assert.deepEqual(p.models.slice(0,2).map(m=>visionFor(p,m)),[true,false])
 for(const m of p.models.slice(0,2))toggleVision(p,m)
 assert.deepEqual(p.models.slice(0,2).map(m=>visionFor(p,m)),[false,true])
 assert.ok(p.models.slice(0,2).every(m=>m.visionOverride===undefined))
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
test('refresh replaces vendor capabilities without forgetting manual IDs or user preferences',()=>{
 const p=router()
 p.models.push({id:'x',name:'x',manual:true,thinking:true,level:'high',turns:9})
 p.selected=['x']
 mergeCatalog(p,[{id:'x',reasoning:{mandatory:true,supported_efforts:['high'],default_effort:'high'}}])
 assert.equal(capabilities(p,p.models[0]).required,true)
 mergeCatalog(p,[{id:'x',reasoning:null,effort:null}])
 const m=p.models[0]
 assert.deepEqual(thinkingOptions(p,m),{})
 assert.deepEqual(m,{id:'x',name:'x',manual:true,thinking:true,level:'high',turns:9})
 mergeCatalog(p,[{id:'other'}])
 assert.equal(p.models.find(x=>x.id==='x').manual,true)
})
test('IME composition and WebKit keycode 229 do not submit',()=>{
 assert.equal(api.composing({isComposing:true,keyCode:13}),true)
 assert.equal(api.composing({isComposing:false,keyCode:229}),true)
 assert.equal(api.composing({isComposing:false,keyCode:13}),false)
})
test('manual IDs and preferences survive a full 10,000-entry remote catalog',()=>{
 const p=router()
 const rows=Array.from({length:10000},(_,i)=>({id:'id-'+i}))
 mergeCatalog(p,rows)
 assert.equal(api.addManual(p,'personal'),true)
 mergeCatalog(p,rows)
 assert.equal(p.models.length,10000)
 assert.deepEqual(visible({providers:[p]})[0].models.map(m=>m.id),[LITE,FLASH,'personal'])
 assert.equal(p.models.find(m=>m.id===LITE).level,'high')
})
