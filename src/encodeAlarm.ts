// Decode locally. The native waveOut player consumes stereo PCM at 24 kHz.
// The clip's original name is for display only, never a path on disk.
const rate = 24_000
const longest = 600

async function checkDuration(file: File) {
  const audio = new Audio()
  const url = URL.createObjectURL(file)
  try {
    await new Promise<void>((resolve, reject) => {
      const finish = () => {clearTimeout(timer); resolve()}
      const timer = window.setTimeout(() => reject(new Error('decode')), 12_000)
      audio.onloadedmetadata = finish
      audio.onerror = finish // Some files lack metadata but decode just fine.
      audio.preload = 'metadata'
      audio.src = url
    })
    if (Number.isFinite(audio.duration) && audio.duration > longest + 1) throw new Error('length')
  } finally {
    audio.onloadedmetadata = audio.onerror = null
    audio.removeAttribute('src')
    audio.load()
    URL.revokeObjectURL(url)
  }
}

export async function alarmPayload(file: File) {
  if (!file.size) throw new Error('decode')
  if (file.size > 96 * 1024 * 1024) throw new Error('size')
  if (file.size > 1024 * 1024) await checkDuration(file)
  let audio = await new OfflineAudioContext(2, 1, rate).decodeAudioData(await file.arrayBuffer())
  if (audio.duration > longest) throw new Error('length')
  if (audio.numberOfChannels > 2) {
    const context = new OfflineAudioContext(2, audio.length, rate)
    const source = context.createBufferSource()
    source.buffer = audio
    source.connect(context.destination)
    source.start()
    audio = await context.startRendering()
  }
  const name = new TextEncoder().encode(file.name)
  if (name.length > 1024) throw new Error('name')
  const data = new Uint8Array(2 + name.length + 4 * audio.length)
  const view = new DataView(data.buffer)
  view.setUint16(0, name.length, true)
  data.set(name, 2)
  const l = audio.getChannelData(0)
  const r = audio.numberOfChannels === 1 ? l : audio.getChannelData(1)
  const pcm = (v: number) => Math.min(32767, Math.max(-32768, Math.round(v * 32768)))
  for (let i = 0, at = 2 + name.length; i < audio.length; i++, at += 4) {
    view.setInt16(at, pcm(l[i]), true)
    view.setInt16(at + 2, pcm(r[i]), true)
  }
  return data
}
