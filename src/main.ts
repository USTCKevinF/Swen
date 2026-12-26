import { createApp } from 'vue'
import ElementPlus from 'element-plus'
import 'element-plus/dist/index.css'
import './index.css'
import App from './App.vue'
import router from './router'
import i18n from './i18n'

window.addEventListener('error', event => {
  console.error('全局错误', event.error)
})

// History operations initialize their shared database on first use.
createApp(App).use(ElementPlus).use(router).use(i18n).mount('#app')
