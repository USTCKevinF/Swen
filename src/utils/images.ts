// Re-encode locally so neither metadata nor the original file is sent.
export const MAX_IMAGES = 4
const MiB = 1024 * 1024
const maxBytes = 2.5 * MiB
export type Attachment = { id: string, file: File, name: string, url: string, full: string }

export function clipboardImages(data: DataTransfer | null): File[] {
  if (!data) return []
  const files = Array.from(data.files || [])
  if (!files.length) {
    for (const item of Array.from(data.items || [])) {
      if (item.kind !== 'file') continue
      const file = item.getAsFile()
      if (file) files.push(file)
    }
  }
  return files.filter(f => f.type.startsWith('image/'))
}
function dataURL(blob: Blob) {
  return new Promise<string>((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(reader.result as string)
    reader.onerror = reader.onabort = () => reject(new Error('read'))
    reader.readAsDataURL(blob)
  })
}
function encode(canvas: HTMLCanvasElement, type: string, quality?: number) {
  return new Promise<Blob>((resolve, reject) =>
    canvas.toBlob(blob => blob ? resolve(blob) : reject(new Error('encode')), type, quality))
}

export async function prepareImage(file: File, hd: boolean, id: string): Promise<Attachment> {
  if (file.size > 20 * MiB || !/^image\/(png|jpe?g|webp|gif|bmp|tiff|heic|heif)$/i.test(file.type)) {
    throw new Error('format')
  }
  const img = new Image()
  const canvas = document.createElement('canvas')
  try {
    img.src = await dataURL(file)
    await img.decode()
    const { naturalWidth: w, naturalHeight: h } = img
    if (!w || !h || w * h > 40e6) throw new Error('size')
    const ctx = canvas.getContext('2d')
    function resize(edge: number) {
      const scale = Math.min(1, edge / Math.max(w, h))
      canvas.width = Math.max(1, Math.round(w * scale))
      canvas.height = Math.max(1, Math.round(h * scale))
      if (!ctx) throw new Error('canvas')
      ctx.fillStyle = '#fff'
      ctx.fillRect(0, 0, canvas.width, canvas.height)
      ctx.imageSmoothingQuality = 'high'
      ctx.drawImage(img, 0, 0, canvas.width, canvas.height)
    }
    resize(hd ? 4096 : 2048)
    // Prefer lossless text screenshots. Limit the combined payload even in HD.
    let blob = file.type === 'image/png' ? await encode(canvas, 'image/png') : null
    if (!blob || blob.size > maxBytes) blob = await encode(canvas, 'image/jpeg', 0.9)
    while (blob.size > maxBytes) {
      const edge = Math.floor(Math.max(canvas.width, canvas.height) * 0.8)
      if (edge < 512) throw new Error('size')
      resize(edge)
      blob = await encode(canvas, 'image/jpeg', 0.86)
    }
    const full = await dataURL(blob)
    resize(120)
    return { id, file, name: file.name, url: canvas.toDataURL('image/jpeg', 0.8), full }
  } finally {
    canvas.width = canvas.height = 0
    img.removeAttribute('src')
  }
}
