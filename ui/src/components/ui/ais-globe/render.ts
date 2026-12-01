/**
 * Dibujo del globo AIS (#1035, #1077) en canvas 2D, sin dependencias. La superficie se calcula
 * píxel a píxel con la proyección ortográfica inversa, en píxeles del dispositivo (nítida con
 * cualquier devicePixelRatio): océano azul profundo que se aclara sobre la plataforma cerca de la
 * costa, tierra en tonos naturales apagados según la latitud (verde oliva en el trópico, arena en
 * los desiertos, gris verdoso al norte, hielo en los polos), con un relieve suave de costa y una
 * línea de costa fina. Encima: rutas, puertos, pasos e íconos planos de buques. Solo dibuja lo
 * que manda el motor: no calcula nada de trading ni de navegación.
 */
import { rotate, slerp, toVec, type Vec3 } from '../route-globe-utils/globe'
import type { LandMask } from './land-mask'
import { HULL, mix } from './styles'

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

type RGB = readonly [number, number, number]

const hex = (c: string): RGB => {
  const p = parseInt(c.slice(1), 16)
  return [(p >> 16) & 255, (p >> 8) & 255, p & 255]
}

export type Palette = {
  space: string
  oceanDeep: string
  oceanShelf: string
  coastLine: string
  ice: string
  /** Tierra por latitud absoluta: [grados, color], de menor a mayor. */
  landByLat: readonly (readonly [number, string])[]
}

/** Paleta tipo Natural Earth: apagada, sin neón. */
export const PALETTE: Palette = {
  space: '#05080d',
  oceanDeep: '#12304d',
  oceanShelf: '#2a5878',
  coastLine: '#e4dcc4',
  ice: '#d5dade',
  landByLat: [
    [0, '#6f7d4e'],
    [12, '#8b8a57'],
    [20, '#b8a174'],
    [32, '#b39f78'],
    [42, '#8e8d66'],
    [55, '#737a62'],
    [66, '#7c8078'],
    [74, '#c4c9cc'],
  ],
}

function landRamp(pal: Palette): RGB[] {
  // Un color por grado de latitud absoluta (0 a 90), interpolado.
  const stops = pal.landByLat.map(([d, c]) => [d, hex(c)] as const)
  return Array.from({ length: 91 }, (_, d) => {
    if (d <= stops[0][0]) return stops[0][1]
    for (let i = 1; i < stops.length; i++) {
      if (d <= stops[i][0]) {
        const [d0, c0] = stops[i - 1]
        const [d1, c1] = stops[i]
        const t = (d - d0) / (d1 - d0)
        return [0, 1, 2].map((k) => c0[k] + (c1[k] - c0[k]) * t) as unknown as RGB
      }
    }
    return hex(pal.ice)
  })
}

const smooth = (a: number, b: number, x: number) => {
  const t = x <= a ? 0 : x >= b ? 1 : (x - a) / (b - a)
  return t * t * (3 - 2 * t)
}

/**
 * Pinta la superficie del globo en `img` (píxeles del dispositivo). `step` > 1 pinta bloques de
 * `step` × `step` (más rápido mientras se arrastra); 1 es la versión nítida.
 */
export function drawLand(
  img: { data: Uint8ClampedArray; width: number; height: number },
  view: View,
  dpr: number,
  mask: LandMask,
  step = 1,
  pal: Palette = PALETTE,
): void {
  const { width: W, height: H } = img
  const buf = new Uint32Array(img.data.buffer, img.data.byteOffset, W * H)
  buf.fill(0)
  const ramp = landRamp(pal)
  const deep = hex(pal.oceanDeep)
  const shelfC = hex(pal.oceanShelf)
  const coast = hex(pal.coastLine)
  const ct = Math.cos(view.tilt)
  const st = Math.sin(view.tilt)
  const cyw = Math.cos(view.yaw)
  const syw = Math.sin(view.yaw)
  const s = Math.max(1, Math.round(step))
  // Paso del relieve: ~1.5 píxeles CSS en grados en el centro.
  const dg = Math.max(0.002, 1.5 / view.r / RAD)
  const x0 = Math.max(0, Math.floor((view.cx - view.r) * dpr))
  const x1 = Math.min(W, Math.ceil((view.cx + view.r) * dpr))
  const y0 = Math.max(0, Math.floor((view.cy - view.r) * dpr))
  const y1 = Math.min(H, Math.ceil((view.cy + view.r) * dpr))
  const rr = view.r * dpr
  for (let gy = y0; gy < y1; gy += s) {
    const ny = -((gy + s / 2) / dpr - view.cy) / view.r
    for (let gx = x0; gx < x1; gx += s) {
      const nx = ((gx + s / 2) / dpr - view.cx) / view.r
      const d2 = nx * nx + ny * ny
      if (d2 > 1) continue
      const nz = Math.sqrt(1 - d2)
      const y = ny * ct + nz * st
      const z1 = -ny * st + nz * ct
      const lon = Math.atan2(nx * cyw - z1 * syw, nx * syw + z1 * cyw) / RAD
      const lat = Math.asin(y < -1 ? -1 : y > 1 ? 1 : y) / RAD
      const m = mask.sample(lon, lat)
      const sh = mask.shelf(lon, lat)
      // Agua: profunda lejos de la costa, más clara sobre la plataforma.
      const k = smooth(0.02, 0.55, sh) * 0.85
      let r = deep[0] + (shelfC[0] - deep[0]) * k
      let g = deep[1] + (shelfC[1] - deep[1]) * k
      let b = deep[2] + (shelfC[2] - deep[2]) * k
      const landK = smooth(0.38, 0.62, m)
      if (landK > 0) {
        const c = ramp[Math.min(90, Math.round(Math.abs(lat)))]
        // Relieve suave: la costa que mira al noroeste un poco más clara, el interior parejo.
        const gxm = mask.shelf(lon + dg, lat) - mask.shelf(lon - dg, lat)
        const gym = mask.shelf(lon, lat + dg) - mask.shelf(lon, lat - dg)
        const lit = 1 + Math.max(-0.12, Math.min(0.12, (gxm - gym) * 0.9)) - 0.06 * sh
        r += (c[0] * lit - r) * landK
        g += (c[1] * lit - g) * landK
        b += (c[2] * lit - b) * landK
      }
      // Línea de costa fina.
      const line = 1 - Math.abs(m - 0.5) * 2
      if (line > 0) {
        const a = smooth(0.25, 1, line) * 0.55
        r += (coast[0] - r) * a
        g += (coast[1] - g) * a
        b += (coast[2] - b) * a
      }
      // Luz: más oscuro hacia el borde del disco.
      const lum = 0.55 + 0.45 * Math.pow(nz, 0.6)
      // Borde del disco suavizado en el último píxel.
      const edge = Math.min(1, (1 - Math.sqrt(d2)) * rr)
      const alpha = Math.round(255 * Math.max(0, edge))
      const px =
        ((alpha << 24) |
          (Math.min(255, Math.round(b * lum)) << 16) |
          (Math.min(255, Math.round(g * lum)) << 8) |
          Math.min(255, Math.round(r * lum))) >>>
        0
      for (let k2 = 0; k2 < s && gy + k2 < H; k2++) {
        const row = (gy + k2) * W
        buf.fill(px, row + gx, Math.min(row + W, row + gx + s))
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

/** Dirección en pantalla (unitaria) de un rumbo en grados desde el norte, en un punto. */
export function screenHeading(
  lon: number,
  lat: number,
  heading: number,
  view: View,
): { x: number; y: number; dx: number; dy: number; z: number } {
  const f = frame(lon, lat)
  const c = projectV(f.u, view)
  const h = heading * RAD
  const dir = [0, 1, 2].map((k) => f.n[k] * Math.cos(h) + f.e[k] * Math.sin(h))
  const t = projectV(
    [f.u[0] + dir[0] * 0.001, f.u[1] + dir[1] * 0.001, f.u[2] + dir[2] * 0.001],
    view,
  )
  const dx = t.x - c.x
  const dy = t.y - c.y
  const l = Math.hypot(dx, dy) || 1
  return { x: c.x, y: c.y, z: c.z, dx: dx / l, dy: dy / l }
}

export type ShipDraw = {
  lon: number
  lat: number
  /** Rumbo en grados desde el norte, en sentido horario; null = sin orientación conocida. */
  heading: number | null
  /** Eslora del ícono en píxeles CSS (fija en pantalla). */
  size: number
  color: string
  alpha?: number
  selected?: boolean
}

/**
 * Ícono plano de un buque: el casco (`HULL`) girado por la proa, con borde oscuro; un punto si no
 * se conoce el rumbo. Tamaño fijo en pantalla. Devuelve el centro en pantalla, o null si está del
 * otro lado del globo.
 */
export function drawShip(
  ctx: CanvasRenderingContext2D,
  d: ShipDraw,
  view: View,
): { x: number; y: number } | null {
  const sh = screenHeading(d.lon, d.lat, d.heading ?? 0, view)
  if (sh.z <= 0.02) return null
  const fade = 0.55 + 0.45 * Math.min(1, sh.z * 3)
  ctx.globalAlpha = (d.alpha ?? 1) * fade
  if (d.selected) {
    ctx.fillStyle = 'rgba(255,255,255,0.22)'
    ctx.beginPath()
    ctx.arc(sh.x, sh.y, d.size * 0.85, 0, Math.PI * 2)
    ctx.fill()
  }
  ctx.fillStyle = d.color
  ctx.strokeStyle = mix(d.color, '#0b0f14', 0.7)
  ctx.lineWidth = 1
  ctx.lineJoin = 'round'
  ctx.beginPath()
  if (d.heading === null) {
    ctx.arc(sh.x, sh.y, Math.max(2.2, d.size * 0.2), 0, Math.PI * 2)
  } else {
    const { dx, dy } = sh
    HULL.forEach(([hx, hy], i) => {
      // x hacia proa, y hacia estribor (a la derecha de la proa).
      const px = sh.x + (dx * hx - dy * hy) * d.size
      const py = sh.y + (dy * hx + dx * hy) * d.size
      if (i === 0) ctx.moveTo(px, py)
      else ctx.lineTo(px, py)
    })
    ctx.closePath()
  }
  ctx.fill()
  ctx.stroke()
  ctx.globalAlpha = 1
  return { x: sh.x, y: sh.y }
}

/** Puerto: un punto chico con aro claro, del color de su tipo, apagado. */
export function drawPort(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  color: string,
  size: number,
): void {
  ctx.globalAlpha = 0.9
  ctx.fillStyle = mix(color, '#1a1f26', 0.25)
  ctx.strokeStyle = 'rgba(236,232,220,0.85)'
  ctx.lineWidth = 1.2
  ctx.beginPath()
  ctx.arc(x, y, size, 0, Math.PI * 2)
  ctx.fill()
  ctx.stroke()
  ctx.globalAlpha = 1
}

/** Paso estrecho: un rombo con borde del color de su estado, relleno tenue. */
export function drawGate(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  color: string,
  size: number,
): void {
  ctx.beginPath()
  ctx.moveTo(x, y - size)
  ctx.lineTo(x + size, y)
  ctx.lineTo(x, y + size)
  ctx.lineTo(x - size, y)
  ctx.closePath()
  ctx.globalAlpha = 0.35
  ctx.fillStyle = color
  ctx.fill()
  ctx.globalAlpha = 0.95
  ctx.strokeStyle = color
  ctx.lineWidth = 1.6
  ctx.stroke()
  ctx.globalAlpha = 1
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
  ctx.lineJoin = 'round'
  const screen: { x: number; y: number; z: number }[] = []
  for (let i = 0; i < pts.length - 1; i++) {
    const a = toVec(pts[i][1], pts[i][0])
    const b = toVec(pts[i + 1][1], pts[i + 1][0])
    const ang = Math.acos(Math.max(-1, Math.min(1, a[0] * b[0] + a[1] * b[1] + a[2] * b[2])))
    const n = Math.max(1, Math.ceil(ang / (0.5 * RAD)))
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
