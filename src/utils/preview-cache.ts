// Only cache HTML strings. Highlight.js result objects also retain the parse tree.
// Bound both the number of entries and the combined key/value length so a
// growing, incomplete code fence cannot retain the whole sequence of prefixes.
export function previewCache(maxChars = 256 * 1024, maxEntries = 96) {
  const values = new Map<string,string>()
  let chars = 0
  function render(kind:string, options:string, source:string, compute:()=>string) {
    if (source.length > maxChars / 2 || maxEntries < 1) return compute()
    const key = kind + ':' + options.length + ':' + options + source
    const old = values.get(key)
    if (old !== undefined) {
      values.delete(key)
      values.set(key,old)
      return old
    }
    const html = compute()
    const size = key.length + html.length
    if (size > maxChars) return html
    for (const [id, value] of values) {
      if (values.size < maxEntries && chars + size <= maxChars) break
      values.delete(id)
      chars -= id.length + value.length
    }
    values.set(key,html)
    chars += size
    return html
  }
  return { render, clear() { values.clear(); chars = 0 } }
}
