import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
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
} else {
  const baseline = JSON.parse(readFileSync(new URL('./original-ui.json', import.meta.url), 'utf8'))
  // Only these surfaces intentionally changed in 1.2. The rest still use
  // the digests from the original release, including the entire chat UI.
  const changed = new Set(['src/components/settings/model.vue','src/views/settings.vue','src-tauri/src/tray.rs'])
  for (const [file, hash] of Object.entries(baseline)) {
    if (changed.has(file)) continue
    assert.equal(digest(file, readFileSync(file)), hash, file)
  }
  const n = Object.keys(baseline).filter(f=>f.endsWith('.vue') && !changed.has(f)).length
  console.log('OK', n, 'unchanged Vue templates and styles, icons, locales and global stylesheet')
}
