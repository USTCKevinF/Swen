import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { existsSync, readFileSync } from 'node:fs'
import { parse } from 'vue/compiler-sfc'
import assert from 'node:assert/strict'
const source = '434a3f3'
const git = (...args) => execFileSync('git', args)
function digest(file, bytes) {
  if (file.endsWith('.vue')) {
    const { descriptor } = parse(bytes.toString('utf8'))
    const ui = [descriptor.template, ...descriptor.styles].map(b => [b?.attrs, b?.content])
    bytes = JSON.stringify(ui)
  }
  return createHash('sha256').update(bytes).digest('hex')
}
if (process.argv.includes('--from-original')) {
  const paths = git('ls-tree','-r','--name-only',source,'src','src-tauri/src/tray.rs',
     'src-tauri/icons','public/logo').toString().trim().split('\n').filter(
     f => !f.startsWith('src/') || f.endsWith('.vue') ||
       /^src\/(assets\/|locales\/|i18n\/|index\.css$)/.test(f))
  const hashes = Object.fromEntries(paths.map(f => [f, digest(f, git('show', source+':'+f))]))
  console.log(JSON.stringify(hashes,null,2))
} else if (process.argv.includes('--from-stream-baseline')) {
  const release = process.argv[3] ?? 'HEAD'
  const original = JSON.parse(readFileSync(new URL('./original-ui.json', import.meta.url), 'utf8'))
  const hashes = {}
  for (const file of git('ls-tree','-r','--name-only',release,'src','src-tauri/src/tray.rs').toString().trim().split('\n')) {
    if (file.endsWith('.vue') || file.endsWith('tray.rs')) {
      const hash = digest(file, git('show', release + ':' + file))
      if (original[file] !== hash) hashes[file] = hash
    }
  }
  console.log(JSON.stringify(hashes,null,2))
} else {
  const baseline = JSON.parse(readFileSync(new URL('./original-ui.json', import.meta.url), 'utf8'))
  // Also cover the provider views introduced or redesigned in 1.2 and the active tray menu.
  Object.assign(baseline, JSON.parse(readFileSync(new URL('./ui-stream-baseline.json', import.meta.url), 'utf8')))
  // 1.3 adds the optional image tray and model capability controls.
  Object.assign(baseline, JSON.parse(readFileSync(new URL('./ui-images.json', import.meta.url), 'utf8')))
  // The desktop labels, settings title bar and tray differ on Windows.
  Object.assign(baseline, JSON.parse(readFileSync(new URL('./ui-windows.json', import.meta.url), 'utf8')))
  const retired = 'src/views/screenshot.vue'
  assert.equal(existsSync(retired), false, 'The old web overlay was retired in favor of native capture')
  delete baseline[retired]
  for (const [file, hash] of Object.entries(baseline)) {
    assert.equal(digest(file, readFileSync(file)), hash, file)
  }
  const n = Object.keys(baseline).filter(f => f.endsWith('.vue')).length
  console.log('OK', n, 'verified Vue templates and styles, tray, icons, locales and global stylesheet')
}
