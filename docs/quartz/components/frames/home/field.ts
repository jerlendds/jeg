import { deflateSync } from "zlib"

/**
 * The home page's pixel field: a seeded, deterministic raster drawn at build time.
 * Horizontal streaks of slate, wheat and oxide over ragged ink bands, quantised to a
 * small palette and dithered, then upscaled in CSS with `image-rendering: pixelated`.
 * Encoded here as a PNG data URI so no image file ships and every build is identical.
 */

const WIDTH = 360
const HEIGHT = 168

// slate, pale slate, wheat, oxide, deep oxide, dark slate, ink
const PALETTE: [number, number, number][] = [
  [0x7b, 0x91, 0x9b],
  [0xa9, 0xb8, 0xb5],
  [0xe7, 0xda, 0x98],
  [0x8c, 0x36, 0x28],
  [0x5e, 0x2a, 0x22],
  [0x4f, 0x60, 0x66],
  [0x1e, 0x24, 0x21],
]

function hash(x: number, y: number, seed: number): number {
  let h = (x * 374761393 + y * 668265263 + seed * 2147483647) | 0
  h = Math.imul(h ^ (h >>> 13), 1274126177)
  h ^= h >>> 16
  return (h >>> 0) / 4294967295
}

function smooth(t: number): number {
  return t * t * (3 - 2 * t)
}

function valueNoise(x: number, y: number, seed: number): number {
  const xi = Math.floor(x)
  const yi = Math.floor(y)
  const xf = smooth(x - xi)
  const yf = smooth(y - yi)
  const a = hash(xi, yi, seed)
  const b = hash(xi + 1, yi, seed)
  const c = hash(xi, yi + 1, seed)
  const d = hash(xi + 1, yi + 1, seed)
  return a + (b - a) * xf + (c - a) * yf + (a - b - c + d) * xf * yf
}

function fbm(x: number, y: number, seed: number): number {
  let total = 0
  let amp = 0.5
  let freq = 1
  for (let i = 0; i < 4; i++) {
    total += amp * valueNoise(x * freq, y * freq, seed + i * 17)
    amp *= 0.5
    freq *= 2
  }
  return total / 0.9375
}

// ink bands: column centre (0-1) and half-width in pixels
const BANDS: [number, number][] = [
  [0.155, 3],
  [0.49, 4],
  [0.79, 3],
]

function pixel(x: number, y: number): number {
  const u = x / WIDTH
  const v = y / HEIGHT
  // streaks: stretched hard along x
  const streak = fbm(x / 46, y / 2.6, 11) * 0.75 + fbm(x / 160, y / 40, 23) * 0.25
  // regions: slow drift from cool (left) to warm (right)
  const region = fbm(x / 170, y / 90, 3) * 0.55 + u * 0.6
  const grain = hash(x, y, 7)

  for (const [centre, half] of BANDS) {
    const edge = half + (fbm(y / 3, centre * 50, 5) - 0.5) * 3
    if (Math.abs(x - centre * WIDTH) < edge && v < 0.88) return 6
  }

  const t = streak + (grain - 0.5) * 0.12
  if (region < 0.55) {
    if (t > 0.66) return 2
    if (t > 0.5) return 1
    if (t < 0.24) return 5
    return 0
  }
  if (region < 0.72) {
    if (t > 0.6) return 2
    if (t < 0.3) return 3
    return t > 0.45 ? 1 : 0
  }
  if (t > 0.64) return 2
  if (t < 0.3) return 4
  return t > 0.48 ? 0 : 3
}

const CRC_TABLE = (() => {
  const table = new Uint32Array(256)
  for (let n = 0; n < 256; n++) {
    let c = n
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1
    table[n] = c >>> 0
  }
  return table
})()

function crc32(buf: Buffer): number {
  let c = 0xffffffff
  for (const byte of buf) c = CRC_TABLE[(c ^ byte) & 0xff] ^ (c >>> 8)
  return (c ^ 0xffffffff) >>> 0
}

function chunk(type: string, data: Buffer): Buffer {
  const len = Buffer.alloc(4)
  len.writeUInt32BE(data.length)
  const body = Buffer.concat([Buffer.from(type, "ascii"), data])
  const crc = Buffer.alloc(4)
  crc.writeUInt32BE(crc32(body))
  return Buffer.concat([len, body, crc])
}

function png(
  width: number,
  height: number,
  colorType: number,
  rows: Buffer,
  plte?: Buffer,
): Buffer {
  const header = Buffer.alloc(13)
  header.writeUInt32BE(width, 0)
  header.writeUInt32BE(height, 4)
  header[8] = 8 // bit depth
  header[9] = colorType
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", header),
    ...(plte ? [chunk("PLTE", plte)] : []),
    chunk("IDAT", deflateSync(rows, { level: 9 })),
    chunk("IEND", Buffer.alloc(0)),
  ])
}

function encodePng(): Buffer {
  // indexed colour: one palette byte per pixel, filter byte 0 per row
  const raw = Buffer.alloc((WIDTH + 1) * HEIGHT)
  for (let y = 0; y < HEIGHT; y++) {
    raw[y * (WIDTH + 1)] = 0
    for (let x = 0; x < WIDTH; x++) raw[y * (WIDTH + 1) + 1 + x] = pixel(x, y)
  }
  return png(WIDTH, HEIGHT, 3, raw, Buffer.from(PALETTE.flat()))
}

// 4x4 Bayer matrix, thresholds 0-15
const BAYER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5]

/**
 * A dithered fade for masks: transparent at the top, opaque at the bottom, stepping
 * through an ordered dither at the field's own pixel scale (360 px across).
 */
function encodeFade(): Buffer {
  const w = WIDTH
  const h = 48
  const raw = Buffer.alloc((w * 2 + 1) * h)
  for (let y = 0; y < h; y++) {
    const row = y * (w * 2 + 1)
    raw[row] = 0
    const level = ((y + 0.5) / h) * 16
    for (let x = 0; x < w; x++) {
      const on = BAYER[(y % 4) * 4 + (x % 4)] < level
      raw[row + 1 + x * 2] = 0
      raw[row + 2 + x * 2] = on ? 255 : 0
    }
  }
  return png(w, h, 4, raw)
}

let cached: string | undefined
let cachedFade: string | undefined

/** The dithered fade mask as a data URI, computed once per build. */
export function ditherFade(): string {
  cachedFade ??= `data:image/png;base64,${encodeFade().toString("base64")}`
  return cachedFade
}

/** The field as a `data:image/png;base64,…` URI, computed once per build. */
export function pixelField(): string {
  cached ??= `data:image/png;base64,${encodePng().toString("base64")}`
  return cached
}
