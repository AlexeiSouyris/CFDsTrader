/**
 * Dibujo del globo AIS (#1035) en canvas 2D, sin dependencias: tierra como matriz de píxeles
 * nítida (cada celda se calcula con la proyección ortográfica inversa y se pinta en píxeles del
 * dispositivo), y encima rutas, puertos, pasos y buques con modelos low-poly sombreados. Solo
 * dibuja lo que manda el motor: no calcula nada de trading ni de navegación.
 */
import { rotate, slerp, toVec, type Vec3 } from '../route-globe-utils/globe'
import type { LandMask } from './land-mask'
import { mix, shade, toneColor, type Mesh } from './models'

export type View = { cx: number; cy: number; r: number; yaw: number; tilt: number }

const RAD = Math.PI / 180

/** De vuelta: la inversa de `rotate` (deshace la inclinación y después el giro). */
export function unrotate(v: Vec3, yaw: number, tilt: number): Vec3 {
  const ct = Math.cos(tilt)
  const st = Math.sin(tilt)
  const y = v[1] * ct + v[2] * st
  const z1 = -v[1] * st + v[2] * ct
  const cy = Math.cos(yaw)
  const sy = Math.sin(yaw)
  return [v[0] * cy - z1 * sy, y, v[0] * sy + z1 * cy]
}

/** El punto del globo bajo un punto de la pantalla (en píxeles CSS), o null fuera del disco. */
export function unproject(x: number, y: number, view: View): { lon: number; lat: number } | null {
  const nx = (x - view.cx) / view.r
  const ny = -(y - view.cy) / view.r
  const d2 = nx * nx + ny * ny
  if (d2 > 1) return null
  const v = unrotate([nx, ny, Math.sqrt(1 - d2)], view.yaw, view.tilt)
  return {
    lat: Math.asin(Math.max(-1, Math.min(1, v[1]))) / RAD,
    lon: Math.atan2(v[0], v[2]) / RAD,
  }
}

export function projectV(v: Vec3, view: View): { x: number; y: number; z: number } {
  const p = rotate(v, view.yaw, view.tilt)
  return { x: view.cx + p[0] * view.r, y: view.cy - p[1] * view.r, z: p[2] }
}

function rgba(hex: string, a = 255): number {
  const p = parseInt(hex.slice(1), 16)
  return ((a << 24) | ((p & 255) << 16) | (p & 0xff00) | ((p >> 16) & 255)) >>> 0
}

export type Palette = {
  space: string
  ocean: string
  oceanDot: string
  land: string
  coast: string
}

export const PALETTE: Palette = {
  space: '#04070c',
  ocean: '#08111d',
  oceanDot: '#0b1a2d',
  land: '#9cc8e0',
  coast: '#d6f0ff',
}

/**
 * Tierra en matriz de puntos: una celda cada `pitch` píxeles CSS, pintada en píxeles del
 * dispositivo (nítida con cualquier devicePixelRatio). Más tenue hacia el borde del disco.
 */
export function drawLand(
  img: { data: Uint8ClampedArray; width: number; height: number },
  view: View,
  dpr: number,
  mask: LandMask,
  pitch: number,
  pal: Palette = PALETTE,
): void {
  const { width: W, height: H } = img
  const buf = new Uint32Array(img.data.buffer, img.data.byteOffset, W * H)
  buf.fill(0)
  const pd = Math.max(2, Math.round(pitch * dpr))
  const ds = Math.max(1, Math.round(pd * 0.74))
  const levels = 8
  const land = Array.from({ length: levels }, (_, i) =>
    rgba(shade(pal.land, 0.45 + (0.7 * i) / (levels - 1))),
  )
  const coast = Array.from({ length: levels }, (_, i) =>
    rgba(shade(pal.coast, 0.5 + (0.6 * i) / (levels - 1))),
  )
  const sea = rgba(pal.oceanDot)
  const ct = Math.cos(view.tilt)
  const st = Math.sin(view.tilt)
  const cyw = Math.cos(view.yaw)
  const syw = Math.sin(view.yaw)
  const x0 = Math.max(0, Math.floor(((view.cx - view.r) * dpr) / pd) * pd)
  const x1 = Math.min(W, Math.ceil((view.cx + view.r) * dpr))
  const y0 = Math.max(0, Math.floor(((view.cy - view.r) * dpr) / pd) * pd)
  const y1 = Math.min(H, Math.ceil((view.cy + view.r) * dpr))
  for (let gy = y0; gy < y1; gy += pd) {
    const ny = -((gy + pd / 2) / dpr - view.cy) / view.r
    for (let gx = x0; gx < x1; gx += pd) {
      const nx = ((gx + pd / 2) / dpr - view.cx) / view.r
      const d2 = nx * nx + ny * ny
      if (d2 > 1) continue
      const nz = Math.sqrt(1 - d2)
      const y = ny * ct + nz * st
      const z1 = -ny * st + nz * ct
      const lon = Math.atan2(nx * cyw - z1 * syw, nx * syw + z1 * cyw) / RAD
      const lat = Math.asin(y < -1 ? -1 : y > 1 ? 1 : y) / RAD
      const m = mask.sample(lon, lat)
      const lvl = Math.min(levels - 1, Math.floor(nz * levels))
      let color: number
      let size = ds
      if (m >= 0.62) color = land[lvl]
      else if (m >= 0.3) color = coast[lvl]
      else {
        color = sea
        size = Math.max(1, Math.round(ds * 0.45))
      }
      const off = Math.floor((ds - size) / 2)
      for (let k = 0; k < size; k++) {
        const row = (gy + off + k) * W
        if (gy + off + k >= H) break
        const a = row + gx + off
        buf.fill(color, a, Math.min(row + W, a + size))
      }
    }
  }
}

/** El tangente local de un punto: este, norte y arriba. */
function frame(lon: number, lat: number): { e: Vec3; n: Vec3; u: Vec3 } {
  const l = lon * RAD
  const p = lat * RAD
  return {
    e: [Math.cos(l), 0, -Math.sin(l)],
    n: [-Math.sin(p) * Math.sin(l), Math.cos(p), -Math.sin(p) * Math.cos(l)],
    u: toVec(lon, lat),
  }
}

const LIGHT: Vec3 = (() => {
  const v: Vec3 = [-0.45, 0.62, 0.65]
  const l = Math.hypot(...v)
  return [v[0] / l, v[1] / l, v[2] / l]
})()

export type MeshDraw = {
  lon: number
  lat: number
  /** Rumbo en grados desde el norte, en sentido horario; null = sin orientación conocida. */
  heading: number | null
  /** Largo en píxeles CSS. */
  size: number
  color: string
  alpha?: number
  /** Exageración de la altura. */
  zScale?: number
}

const CARGO = { c1: '#d8473b', c2: '#2f80c9', c3: '#e8b83a' }
const PITCH = 52 * RAD

/** Dibuja un modelo low-poly sobre el globo, con caras ocultas descartadas y luz fija. */
export function drawMesh(
  ctx: CanvasRenderingContext2D,
  mesh: Mesh,
  d: MeshDraw,
  view: View,
): boolean {
  const f = frame(d.lon, d.lat)
  const h = (d.heading ?? 0) * RAD
  const fwd: Vec3 = [0, 1, 2].map(
    (k) => f.n[k] * Math.cos(h) + f.e[k] * Math.sin(h),
  ) as unknown as Vec3
  const stb: Vec3 = [0, 1, 2].map(
    (k) => -f.n[k] * Math.sin(h) + f.e[k] * Math.cos(h),
  ) as unknown as Vec3
  const k = d.size / view.r
  const zs = d.zScale ?? 1
  const world = (v: Vec3): Vec3 => [
    f.u[0] + k * (v[0] * fwd[0] + v[1] * stb[0] + v[2] * zs * f.u[0]),
    f.u[1] + k * (v[0] * fwd[1] + v[1] * stb[1] + v[2] * zs * f.u[1]),
    f.u[2] + k * (v[0] * fwd[2] + v[1] * stb[2] + v[2] * zs * f.u[2]),
  ]
  const center = projectV(f.u, view)
  if (center.z <= 0.02) return false
  // Vista de tres cuartos: el modelo se inclina `PITCH` hacia quien mira, para que se vea en 3D
  // aunque el globo se mire de frente.
  const cr = rotate(f.u, view.yaw, view.tilt)
  const cp = Math.cos(PITCH)
  const sp = Math.sin(PITCH)
  const lean = (o: Vec3): Vec3 => [o[0], o[1] * cp + o[2] * sp, -o[1] * sp + o[2] * cp]
  const pts = mesh.verts.map((v) => {
    const r = rotate(world(v), view.yaw, view.tilt)
    const o = lean([r[0] - cr[0], r[1] - cr[1], r[2] - cr[2]])
    return { x: center.x + o[0] * view.r, y: center.y - o[1] * view.r, z: o[2] }
  })
  const faces = mesh.faces
    .map((face) => {
      const nw: Vec3 = [0, 1, 2].map(
        (i) => face.n[0] * fwd[i] + face.n[1] * stb[i] + face.n[2] * f.u[i],
      ) as unknown as Vec3
      const nr = lean(rotate(nw, view.yaw, view.tilt))
      const depth = face.idx.reduce((s, i) => s + pts[i].z, 0) / face.idx.length
      return { face, nr, depth }
    })
    .filter((x) => x.nr[2] > 0.01)
    .sort((a, b) => a.depth - b.depth)
  ctx.globalAlpha = d.alpha ?? 1
  ctx.lineJoin = 'round'
  ctx.lineWidth = 0.6
  for (const { face, nr } of faces) {
    const lum = 0.42 + 0.72 * Math.max(0, nr[0] * LIGHT[0] + nr[1] * LIGHT[1] + nr[2] * LIGHT[2])
    const col = shade(toneColor(face.tone, d.color, CARGO), lum)
    ctx.fillStyle = col
    ctx.strokeStyle = col
    ctx.beginPath()
    face.idx.forEach((i, j) =>
      j === 0 ? ctx.moveTo(pts[i].x, pts[i].y) : ctx.lineTo(pts[i].x, pts[i].y),
    )
    ctx.closePath()
    ctx.fill()
    ctx.stroke()
  }
  ctx.globalAlpha = 1
  return true
}

/** Flecha plana (lejos) o punto (sin rumbo conocido), para cuando el modelo no se distingue. */
export function drawMarker(ctx: CanvasRenderingContext2D, d: MeshDraw, view: View): boolean {
  const f = frame(d.lon, d.lat)
  const c = projectV(f.u, view)
  if (c.z <= 0.02) return false
  ctx.globalAlpha = (d.alpha ?? 1) * (0.45 + 0.55 * c.z)
  ctx.fillStyle = d.color
  ctx.strokeStyle = mix(d.color, '#000000', 0.6)
  ctx.lineWidth = 1
  if (d.heading === null) {
    ctx.beginPath()
    ctx.arc(c.x, c.y, Math.max(1.6, d.size * 0.22), 0, Math.PI * 2)
    ctx.fill()
    ctx.stroke()
  } else {
    const h = d.heading * RAD
    const dir: Vec3 = [0, 1, 2].map(
      (k) => f.n[k] * Math.cos(h) + f.e[k] * Math.sin(h),
    ) as unknown as Vec3
    const t = projectV(
      [f.u[0] + dir[0] * 0.01, f.u[1] + dir[1] * 0.01, f.u[2] + dir[2] * 0.01],
      view,
    )
    let dx = t.x - c.x
    let dy = t.y - c.y
    const l = Math.hypot(dx, dy) || 1
    dx /= l
    dy /= l
    const s = Math.max(3.5, d.size * 0.5)
    ctx.beginPath()
    ctx.moveTo(c.x + dx * s, c.y + dy * s)
    ctx.lineTo(c.x - dx * s * 0.7 - dy * s * 0.55, c.y - dy * s * 0.7 + dx * s * 0.55)
    ctx.lineTo(c.x - dx * s * 0.35, c.y - dy * s * 0.35)
    ctx.lineTo(c.x - dx * s * 0.7 + dy * s * 0.55, c.y - dy * s * 0.7 - dx * s * 0.55)
    ctx.closePath()
    ctx.fill()
    ctx.stroke()
  }
  ctx.globalAlpha = 1
  return true
}

/** Polilínea por gran círculo entre puntos [lat, lon], solo los tramos del lado visible. */
export function drawPath(
  ctx: CanvasRenderingContext2D,
  pts: readonly (readonly [number, number])[],
  view: View,
  style: { color: string; width: number; dash?: number[]; alpha?: number },
): { x: number; y: number } | null {
  if (pts.length < 2) return null
  ctx.strokeStyle = style.color
  ctx.lineWidth = style.width
  ctx.setLineDash(style.dash ?? [])
  ctx.globalAlpha = style.alpha ?? 1
  ctx.lineCap = 'round'
  const screen: { x: number; y: number; z: number }[] = []
  for (let i = 0; i < pts.length - 1; i++) {
    const a = toVec(pts[i][1], pts[i][0])
    const b = toVec(pts[i + 1][1], pts[i + 1][0])
    const ang = Math.acos(Math.max(-1, Math.min(1, a[0] * b[0] + a[1] * b[1] + a[2] * b[2])))
    const n = Math.max(1, Math.ceil(ang / (2 * RAD)))
    for (let s = i === 0 ? 0 : 1; s <= n; s++) screen.push(projectV(slerp(a, b, s / n), view))
  }
  ctx.beginPath()
  let drawing = false
  for (const p of screen) {
    if (p.z <= 0) {
      drawing = false
      continue
    }
    if (drawing) ctx.lineTo(p.x, p.y)
    else ctx.moveTo(p.x, p.y)
    drawing = true
  }
  ctx.stroke()
  ctx.setLineDash([])
  ctx.globalAlpha = 1
  const visible = screen.filter((p) => p.z > 0)
  return visible.length ? visible[Math.floor(visible.length / 2)] : null
}
