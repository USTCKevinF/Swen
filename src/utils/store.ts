import { type Store,load } from '@tauri-apps/plugin-store'
import { appConfigDir,join } from '@tauri-apps/api/path'
export let store:Store|null=null
export async function initStore(){
  store=await load(await join(await appConfigDir(),'config.json'),{autoSave:false})
}
