/**
 * Geometría del globo de rutas (#903): vectores en la esfera unitaria, giro, interpolación por
 * círculo máximo (slerp), puntos de tierra y el dibujo del globo en un canvas 2D. Solo dibujo: no
 * calcula nada de trading ni de navegación.
 */
import { isLand } from './land'

export type Vec3 = readonly [number, number, number]

const RAD = Math.PI / 180

/** Longitud y latitud en grados a un vector de la esfera unitaria (y hacia el norte, z hacia la vista). */
export function toVec(lon: number, lat: number): Vec3 {
  const l = lon * RAD
  const p = lat * RAD
  return [Math.cos(p) * Math.sin(l), Math.sin(p), Math.cos(p) * Math.cos(l)]
}

/** Gira primero alrededor del eje norte (`yaw`) y después inclina hacia la vista (`tilt`). */
export function rotate(v: Vec3, yaw: number, tilt: number): Vec3 {
  const cy = Math.cos(yaw)
  const sy = Math.sin(yaw)
  const x = v[0] * cy + v[2] * sy
  const z = -v[0] * sy + v[2] * cy
  const ct = Math.cos(tilt)
  const st = Math.sin(tilt)
  return [x, v[1] * ct - z * st, v[1] * st + z * ct]
}

/** Ángulo entre dos vectores unitarios, en radianes. */
export function angle(a: Vec3, b: Vec3): number {
  const d = a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
  return Math.acos(Math.min(1, Math.max(-1, d)))
}

/** Interpolación por círculo máximo entre dos vectores unitarios, `u` entre 0 y 1. */
export function slerp(a: Vec3, b: Vec3, u: number): Vec3 {
  const w = angle(a, b)
  if (w < 1e-6) return a
  const s = Math.sin(w)
  const ka = Math.sin((1 - u) * w) / s
  const kb = Math.sin(u * w) / s
  return [a[0] * ka + b[0] * kb, a[1] * ka + b[1] * kb, a[2] * ka + b[2] * kb]
}

const cache = new Map<number, Vec3[]>()

/**
 * Puntos de tierra: una espiral de Fibonacci de `n` puntos sobre toda la esfera, filtrada por la
 * máscara de continentes. Se calcula una vez por `n`.
 */
export function landDots(n: number): Vec3[] {
  const hit = cache.get(n)
  if (hit) return hit
  const out: Vec3[] = []
  const golden = Math.PI * (3 - Math.sqrt(5))
  for (let i = 0; i < n; i++) {
    const y = 1 - (2 * (i + 0.5)) / n
    const r = Math.sqrt(1 - y * y)
    const th = golden * i
    const v: Vec3 = [r * Math.sin(th), y, r * Math.cos(th)]
    const lat = Math.asin(y) / RAD
    const lon = Math.atan2(v[0], v[2]) / RAD
    if (isLand(lon, lat)) out.push(v)
  }
  cache.set(n, out)
  return out
}

export type View = { cx: number; cy: number; r: number; yaw: number; tilt: number }

/** Punto proyectado (ortográfica) y su profundidad: `z > 0` está del lado visible. */
export function project(v: Vec3, view: View): { x: number; y: number; z: number } {
  const p = rotate(v, view.yaw, view.tilt)
  return { x: view.cx + p[0] * view.r, y: view.cy - p[1] * view.r, z: p[2] }
}

/** Dibuja el disco del globo y los puntos de tierra visibles, más tenues hacia el borde. */
export function drawGlobe(
  ctx: CanvasRenderingContext2D,
  dots: readonly Vec3[],
  view: View,
  colors: { ground: string; land: string },
): void {
  ctx.beginPath()
  ctx.arc(view.cx, view.cy, view.r, 0, Math.PI * 2)
  ctx.fillStyle = colors.ground
  ctx.fill()
  ctx.fillStyle = colors.land
  const size = Math.max(0.8, view.r / 260)
  for (const d of dots) {
    const p = project(d, view)
    if (p.z <= 0.02) continue
    ctx.globalAlpha = 0.25 + 0.6 * p.z
    ctx.fillRect(p.x - size / 2, p.y - size / 2, size, size)
  }
  ctx.globalAlpha = 1
}
