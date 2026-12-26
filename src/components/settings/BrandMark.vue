<script setup lang="ts">
defineProps<{kind:string}>()
</script>
<template>
  <span :class="['provider-mark',kind]" aria-hidden="true">
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="2">
      <path v-if="kind==='router'" d="M2 12h3c6 0 7-7 13-7h3m-3-3 3 3-3 3M6 12c5 0 6 7 12 7h3m-3-3 3 3-3 3"/>
      <g v-else-if="kind==='deep'">
        <path fill="currentColor" stroke="none" d="M2 9.8c2-3.4 5.8-4.1 9.7-.4l4.5 4.4 2-3.1c-1-2-1-4 .2-5.5l1.8 2.1 2.9-.5c.2 1.9-.7 3.4-2.9 4.4-1 6-4.5 8.5-10.1 7.5C5.9 18 2.2 14.9 2 9.8Z"/>
        <circle cx="6.5" cy="11.1" r="1.1" fill="white" stroke="none"/>
        <path d="m7.5 8.2 6.1 5.9q1.6 1.8 3.2.7" stroke="white" stroke-width="1.5"/>
      </g>
      <path v-else-if="kind==='ali'" d="M8 5H5a3 3 0 0 0-3 3v8a3 3 0 0 0 3 3h3m8-14h3a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3h-3M8 12h8" stroke-width="2.5"/>
      <path v-else d="M10 14a4.7 4.7 0 0 0 6.7-.1l4-4A4.7 4.7 0 0 0 14 3.3l-2.4 2.4M14 10a4.7 4.7 0 0 0-6.7.1l-4 4a4.7 4.7 0 0 0 6.7 6.6l2.4-2.4"/>
    </svg>
  </span>
</template>
<style scoped>
.provider-mark{display:grid;place-items:center;width:34px;height:34px;border-radius:11px;flex:none;background:#e6f5f1;color:#348375}
.provider-mark.router{color:#7360c7;background:#f0edfc}
.provider-mark.deep{color:#4179d7;background:#e9f2ff}
.provider-mark.ali{color:#cd7231;background:#fff1e6}
.provider-mark svg{width:60%;height:60%}
</style>
