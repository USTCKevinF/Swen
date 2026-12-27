import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { transformSync } from 'esbuild'
import * as vue from 'vue'

const source = readFileSync(new URL('../src/composables/usePreferences.ts', import.meta.url), 'utf8')
const { code } = transformSync(source, { loader: 'ts', format: 'cjs' })
const idle = () => new Promise(resolve => setImmediate(resolve))

function setup({ label = 'settings', snapshot = {}, save, subscribing } = {}) {
  const writes = [], errors = []
  let close, receive, reads = 0, stops = 0
  const mocks = {
    vue: { ...vue, onUnmounted: fn => { close = fn } },
    'element-plus': { ElMessage: { error: msg => errors.push(msg) } },
    '@tauri-apps/api/event': {
      async listen(name, fn) {
        assert.equal(name, 'language_changed')
        receive = fn
        await subscribing
        return () => { stops++ }
      }
    },
    '@tauri-apps/api/core': {
      async invoke(command, args) {
        if (command === 'load_preferences') {
          reads++
          return snapshot
        }
        assert.equal(command, 'save_preference')
        writes.push(args)
        return save?.(args)
      }
    }
  }
  const module = { exports: {} }
  new Function('module', 'require', code)(module, name => mocks[name])
  const prefs = module.exports.usePreferences(label)
  return {
    prefs, writes, errors, close,
    notify: payload => receive({ payload }),
    reads: () => reads, stops: () => stops
  }
}

test('initial, missing, false and unchanged preferences never write back', async () => {
  const { prefs, writes, reads } = setup({ snapshot: { language: 'en', rememberSize: false } })
  await idle()
  assert.equal(reads(), 1)
  assert.equal(prefs.isConfigLoaded.value, true)
  assert.equal(prefs.language.value, 'en')
  assert.equal(prefs.windowPosition.value, 'center')
  assert.equal(prefs.rememberSize.value, false)
  prefs.language.value = 'en'
  await idle()
  assert.deepEqual(writes, [])
  prefs.rememberSize.value = true
  await idle()
  assert.deepEqual(writes, [{ key: 'rememberSize', value: true }])
})

test('an edit made before loading finishes wins over the initial value', async () => {
  let release
  const { prefs, writes } = setup({ snapshot: new Promise(r => { release = r }) })
  prefs.language.value = 'en'
  assert.equal(prefs.language.value, 'en')
  release({ language: 'zh', rememberSize: true })
  await idle()
  assert.equal(prefs.language.value, 'en')
  assert.equal(prefs.rememberSize.value, true)
  assert.deepEqual(writes, [{ key: 'language', value: 'en' }])
})

test('only one save per key can run, a later failed edit reverts to the last success', async () => {
  let release
  const { prefs, writes, errors } = setup({
    save: ({ value }) => {
      if (value === 'remember') return new Promise(r => { release = r })
      throw Error('disk full')
    }
  })
  prefs.windowPosition.value = 'remember'
  await idle()
  prefs.windowPosition.value = 'center'
  prefs.windowPosition.value = 'followMouse'
  await idle()
  assert.equal(writes.length, 1)
  release()
  await idle()
  assert.equal(prefs.windowPosition.value, 'remember')
  assert.deepEqual(writes.map(w => w.value), ['remember', 'followMouse'])
  assert.equal(errors.length, 1)
})

test('a stale failure cannot discard a newer choice', async () => {
  let fail
  const { prefs, errors, writes } = setup({
    save: ({ value }) => value === 'remember' ? new Promise((_, reject) => { fail = reject }) : undefined
  })
  prefs.windowPosition.value = 'remember'
  await idle()
  prefs.windowPosition.value = 'followMouse'
  fail(Error('busy'))
  await idle()
  assert.equal(prefs.windowPosition.value, 'followMouse')
  assert.equal(writes.length, 2)
  assert.deepEqual(errors, [])
})

test('language events beat late reads, never echo and stop on unmount', async () => {
  let release
  const { prefs, notify, close, writes, stops } = setup({
    label: 'home', snapshot: new Promise(r => { release = r })
  })
  await idle()
  notify('en')
  release({ language: 'zh' })
  await idle()
  assert.equal(prefs.language.value, 'en')
  notify('zh')
  assert.equal(prefs.language.value, 'zh')
  close()
  notify('en')
  assert.equal(stops(), 1)
  assert.equal(prefs.language.value, 'zh')
  assert.deepEqual(writes, [])
})

test('closing during subscription releases a late listener and skips the read', async () => {
  let ready
  const { close, stops, reads } = setup({ label: 'home', subscribing: new Promise(r => { ready = r }) })
  close()
  ready()
  await idle()
  assert.equal(stops(), 1)
  assert.equal(reads(), 0)
})

test('a failed read shows defaults without persisting them', async () => {
  const { prefs, writes, errors } = setup({ snapshot: Promise.reject(Error('offline')) })
  await idle()
  assert.equal(prefs.isConfigLoaded.value, true)
  assert.equal(prefs.language.value, 'zh')
  assert.equal(errors.length, 1)
  assert.deepEqual(writes, [])
})
