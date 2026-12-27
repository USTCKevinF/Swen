import { createRouter, createWebHashHistory, RouteRecordRaw } from 'vue-router'
import home from '../views/home.vue'
import Default from '../views/default.vue'
import settings from '../views/settings.vue'
const routes: RouteRecordRaw[] = [
  {
    path: '/',
    name: 'Default',
    component: Default
  },
  {
    path: '/home',
    name: 'Home',
    component: home
  },
  {
    path: '/settings',
    name: 'Settings',
    component: settings
  }
]

const router = createRouter({
  history: createWebHashHistory(),
  routes
})

export default router