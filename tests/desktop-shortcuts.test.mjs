import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { transformSync } from 'esbuild'
import { ref } from 'vue'
import { parse } from 'vue/compiler-sfc'

// Exercise the real settings script with no desktop registration or store writes.
const file = new URL('../src/components/settings/shortcut.vue', import.meta.url)
const script = parse(readFileSync(file, 'utf8')).descriptor.scriptSetup.content
const { code } = transformSync(script.replace(/^import .*$/gm, ''), { loader: 'ts' })
const component = new Function('api', `
  const { ref, useI18n, invoke, ElMessage, document, HTMLInputElement, isWindows } = api;
  ${code}
  return { loaded, selectionTranslate, ocr, callSwen, setOcr, keyDown, handleFocus, registerHandler };
`)

async function setup(delay, isWindows = false) {
  const errors = [], calls = []
  const values = {
    shortcut_text_selection: 'Option+E',
    shortcut_screenshot_ocr: 'Option+R',
    shortcut_app_activation: 'Option+Q'
  }
  const ui = component({
    ref, isWindows, useI18n: () => ({}),
    document: { activeElement: null }, HTMLInputElement: class {},
    ElMessage: { success() {}, error: msg => errors.push(msg) },
    async invoke(command, { name, shortcut } = {}) {
      if (command === 'load_shortcuts') {
        await delay
        return { ...values }
      }
      calls.push([command, name, shortcut])
      if (Object.keys(values).some(k => k !== name && values[k] === shortcut)) throw Error('conflict')
      values[name] = shortcut
    }
  })
  if (!delay) await ui.loaded
  function type(code) {
    ui.keyDown({ preventDefault() {}, altKey: true, code }, ui.setOcr)
  }
  return { ui, type, values, calls, errors }
}

test('focus, modifier alone and typing only affect shortcut drafts', async () => {
  const { ui, type, values, calls } = await setup()
  assert.equal(ui.selectionTranslate.value, 'Option+E')
  assert.equal(ui.callSwen.value, 'Option+Q')
  await ui.handleFocus(ui.ocr.value, ui.setOcr)
  type('AltLeft')
  assert.equal(ui.ocr.value, 'Option+R')
  type('KeyT')
  assert.equal(ui.ocr.value, 'Option+T')
  assert.equal(values.shortcut_screenshot_ocr, 'Option+R')
  assert.deepEqual(calls, [])
})

test('save commits once, conflict rolls back to latest saved shortcut', async () => {
  const { ui, type, values, calls, errors } = await setup()
  const save = () => ui.registerHandler('shortcut_screenshot_ocr', ui.ocr.value)
  type('KeyT')
  await Promise.all([save(), save()])
  assert.deepEqual(calls, [['update_shortcut_from_frontend', 'shortcut_screenshot_ocr', 'Option+T']])
  type('KeyE')
  await save()
  assert.match(errors[0], /conflict/)
  assert.equal(values.shortcut_screenshot_ocr, 'Option+T')
  assert.equal(ui.ocr.value, 'Option+T')
  assert.equal(values.shortcut_text_selection, 'Option+E')
})

test('a pending save cannot overwrite a newer draft', async () => {
  const { ui, type, values } = await setup()
  type('KeyT')
  const pending = ui.registerHandler('shortcut_screenshot_ocr', ui.ocr.value)
  type('KeyZ')
  await pending
  assert.equal(ui.ocr.value, 'Option+Z')
  assert.equal(values.shortcut_screenshot_ocr, 'Option+T')
})

test('loading shortcuts preserves a cleared draft and waits for an early save', async () => {
  let release
  const waiting = new Promise(resolve => { release = resolve })
  const { ui, type, calls } = await setup(waiting)
  type('KeyT')
  const save = ui.registerHandler('shortcut_screenshot_ocr', ui.ocr.value)
  ui.keyDown({ preventDefault() {}, keyCode: 8 }, ui.setOcr)
  assert.deepEqual(calls, [])
  release()
  await save
  assert.deepEqual(calls, [['update_shortcut_from_frontend', 'shortcut_screenshot_ocr', 'Option+T']])
  assert.equal(ui.ocr.value, '')
})

test('Windows labels and sends Alt, while the Win key registers as Super', async () => {
  const { ui, type, calls } = await setup(undefined, true)
  assert.equal(ui.selectionTranslate.value, 'Alt+E')
  assert.equal(ui.callSwen.value, 'Alt+Q')
  assert.equal(ui.ocr.value, 'Alt+R')
  type('KeyW')
  await ui.registerHandler('shortcut_screenshot_ocr', ui.ocr.value)
  assert.equal(calls[0][2], 'Alt+W')
  ui.keyDown({ preventDefault() {}, shiftKey: true, metaKey: true, code: 'KeyT' }, ui.setOcr)
  await ui.registerHandler('shortcut_screenshot_ocr', ui.ocr.value)
  assert.equal(calls[1][2], 'Shift+Super+T')
  assert.equal(ui.ocr.value, 'Shift+Win+T')
})
