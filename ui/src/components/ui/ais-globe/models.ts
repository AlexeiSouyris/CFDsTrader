/**
 * Modelos 3D low-poly propios del globo AIS (#1035), armados en código (sin archivos bajados): un
 * casco con proa en punta y lo que distingue a cada categoría (castillo a popa, domos de GNL,
 * tanques de GLP, pilas de contenedores, escotillas de granel, grúas de carga general). También los
 * marcadores de puertos y pasos estrechos. Coordenadas locales: x hacia proa, y a estribor, z hacia
 * arriba; eslora 1 (de -0.5 a 0.5). Solo dibujo.
 */
import { CATEGORIES } from '@/lib/ais-contracts'
import type { AisVessel, Category, ChokepointState, PortKind } from '@/lib/ais-contracts'

export type V3 = [number, number, number]
export type Tone = 'hull' | 'deck' | 'house' | 'accent' | 'c1' | 'c2' | 'c3' | 'dome' | 'dark'
export type Face = { idx: number[]; tone: Tone; n: V3 }
export type Mesh = { verts: V3[]; faces: Face[] }

/** Colores y nombres de cada categoría. Los petroleros, en rojo vivo. */
export const CATEGORY_STYLE: Record<Category, { label: string; color: string; short: string }> = {
  tanker_crude: { label: 'Petrolero de crudo', color: '#ff2a2a', short: 'Crudo' },
  tanker_product: { label: 'Petrolero de productos', color: '#ff6a3d', short: 'Productos' },
  tanker: { label: 'Buque tanque (sin separar)', color: '#ff4f5e', short: 'Tanque' },
  gas_lng: { label: 'Gasero GNL', color: '#29c7ff', short: 'GNL' },
  gas_lpg: { label: 'Gasero GLP', color: '#a07bff', short: 'GLP' },
  container_ulcv: { label: 'Portacontenedores ULCV (≥ 366 m)', color: '#ffd23f', short: 'ULCV' },
  container: { label: 'Portacontenedores', color: '#f2a93b', short: 'Contenedores' },
  bulk: { label: 'Granelero', color: '#8fd65a', short: 'Granel' },
  general_cargo: { label: 'Carga general', color: '#3fd6b5', short: 'Carga general' },
  cargo: { label: 'Carga (sin separar)', color: '#9aa7b8', short: 'Carga' },
  other: { label: 'Otro', color: '#6f7a88', short: 'Otro' },
}

export const UNCLASSIFIED = { label: 'Sin clasificar todavía', color: '#c7ccd4', short: '¿?' }

export const STATE_STYLE: Record<ChokepointState, { label: string; color: string }> = {
  normal: { label: 'normal', color: '#3ecf8e' },
  reducido: { label: 'reducido', color: '#ffb020' },
  casi_cerrado: { label: 'casi cerrado', color: '#ff3b3b' },
  sin_datos: { label: 'sin datos', color: '#8b94a3' },
}

export const PORT_COLOR: Record<PortKind, string> = {
  crude: '#ff2a2a',
  product: '#ff6a3d',
  lng: '#29c7ff',
  lpg: '#a07bff',
  container: '#ffd23f',
  bulk: '#8fd65a',
}

class Builder {
  verts: V3[] = []
  faces: Face[] = []

  /** Agrega una pieza; las normales apuntan hacia afuera de su centro. */
  part(verts: V3[], faces: [number[], Tone][]) {
    const base = this.verts.length
    const c: V3 = [0, 0, 0]
    for (const v of verts) for (let k = 0; k < 3; k++) c[k] += v[k] / verts.length
    this.verts.push(...verts)
    for (const [first, tone] of faces) {
      let idx = first
      const [a, b, d] = idx.map((i) => verts[i])
      let n = cross(sub(b, a), sub(d, a))
      const fc: V3 = [0, 0, 0]
      for (const i of idx) for (let k = 0; k < 3; k++) fc[k] += verts[i][k] / idx.length
      if (dot(n, sub(fc, c)) < 0) {
        n = [-n[0], -n[1], -n[2]]
        idx = [...idx].reverse()
      }
      this.faces.push({ idx: idx.map((i) => i + base), tone, n: norm(n) })
    }
  }

  box(x0: number, x1: number, y0: number, y1: number, z0: number, z1: number, tone: Tone) {
    const v: V3[] = [
      [x0, y0, z0],
      [x1, y0, z0],
      [x1, y1, z0],
      [x0, y1, z0],
      [x0, y0, z1],
      [x1, y0, z1],
      [x1, y1, z1],
      [x0, y1, z1],
    ]
    this.part(v, [
      [[4, 5, 6, 7], tone],
      [[0, 1, 5, 4], tone],
      [[1, 2, 6, 5], tone],
      [[2, 3, 7, 6], tone],
      [[3, 0, 4, 7], tone],
    ])
  }

  /** Casco: cubierta con proa en punta a la altura `h`, fondo más angosto. */
  hull(w: number, h: number, bow = 0.32) {
    const deck: [number, number][] = [
      [-0.5, -w],
      [bow, -w],
      [0.5, 0],
      [bow, w],
      [-0.5, w],
    ]
    const v: V3[] = [
      ...deck.map(([x, y]) => [x, y, h] as V3),
      ...deck.map(([x, y]) => [x * 0.97, y * 0.7, 0] as V3),
    ]
    const n = deck.length
    const faces: [number[], Tone][] = [[[0, 1, 2, 3, 4], 'deck']]
    for (let i = 0; i < n; i++) faces.push([[i, (i + 1) % n, n + ((i + 1) % n), n + i], 'hull'])
    this.part(v, faces)
  }

  /** Prisma de `k` lados alrededor del eje z (o del eje x si `along`), para tanques y columnas. */
  prism(
    cx: number,
    cy: number,
    cz: number,
    r: number,
    len: number,
    k: number,
    tone: Tone,
    along = false,
  ) {
    const ring = (o: number): V3[] =>
      Array.from({ length: k }, (_, i) => {
        const a = (i / k) * Math.PI * 2
        const u = Math.cos(a) * r
        const w = Math.sin(a) * r
        return along ? [cx + o, cy + u, cz + w] : [cx + u, cy + w, cz + o]
      })
    const v = [...ring(along ? -len / 2 : 0), ...ring(along ? len / 2 : len)]
    const faces: [number[], Tone][] = [
      [Array.from({ length: k }, (_, i) => k + i), tone],
      [Array.from({ length: k }, (_, i) => i), tone],
    ]
    for (let i = 0; i < k; i++) faces.push([[i, (i + 1) % k, k + ((i + 1) % k), k + i], tone])
    this.part(v, faces)
  }

  /** Domo de GNL: dos anillos y una punta. */
  dome(cx: number, z0: number, r: number) {
    const k = 8
    const ring = (rr: number, z: number): V3[] =>
      Array.from({ length: k }, (_, i) => {
        const a = (i / k) * Math.PI * 2
        return [cx + Math.cos(a) * rr, Math.sin(a) * rr, z]
      })
    const v: V3[] = [...ring(r, z0), ...ring(r * 0.72, z0 + r * 0.62), [cx, 0, z0 + r]]
    const faces: [number[], Tone][] = []
    for (let i = 0; i < k; i++) {
      faces.push([[i, (i + 1) % k, k + ((i + 1) % k), k + i], 'dome'])
      faces.push([[k + i, k + ((i + 1) % k), 2 * k], 'dome'])
    }
    this.part(v, faces)
  }

  done(): Mesh {
    return { verts: this.verts, faces: this.faces }
  }
}

function sub(a: V3, b: V3): V3 {
  return [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
function cross(a: V3, b: V3): V3 {
  return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
function dot(a: V3, b: V3): number {
  return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
function norm(a: V3): V3 {
  const l = Math.hypot(...a) || 1
  return [a[0] / l, a[1] / l, a[2] / l]
}

// Manga y puntal exagerados (un buque real es ~6 veces más largo que ancho): se ven mejor así.
const W = 0.1
const H = 0.07

function tanker(): Mesh {
  const b = new Builder()
  b.hull(W, H)
  b.box(-0.5, -0.36, -W * 0.85, W * 0.85, H, H + 0.09, 'house')
  b.box(-0.47, -0.4, -W * 0.3, W * 0.3, H + 0.09, H + 0.13, 'dark')
  b.box(-0.34, 0.36, -0.006, 0.006, H, H + 0.012, 'accent')
  b.box(-0.04, 0.04, -W * 0.7, W * 0.7, H, H + 0.02, 'accent')
  return b.done()
}

function lng(): Mesh {
  const b = new Builder()
  b.hull(W, H)
  for (const x of [-0.24, -0.06, 0.12, 0.3]) b.dome(x, H, W * 0.95)
  b.box(-0.5, -0.38, -W * 0.85, W * 0.85, H, H + 0.09, 'house')
  return b.done()
}

function lpg(): Mesh {
  const b = new Builder()
  b.hull(W, H)
  for (const x of [-0.2, 0.02, 0.24]) b.prism(x, 0, H + 0.035, 0.035, 0.18, 6, 'dome', true)
  b.box(-0.5, -0.37, -W * 0.85, W * 0.85, H, H + 0.09, 'house')
  return b.done()
}

function container(ulcv: boolean): Mesh {
  const b = new Builder()
  b.hull(W, H, 0.36)
  const bays = ulcv ? [-0.38, -0.26, -0.14, 0.06, 0.18, 0.3] : [-0.3, -0.18, -0.06, 0.06, 0.18]
  const tones: Tone[] = ['c1', 'c2', 'c3']
  bays.forEach((x, i) => {
    const z = H + (ulcv ? 0.07 : 0.05)
    b.box(x - 0.05, x + 0.05, -W * 0.82, 0, H, z, tones[i % 3])
    b.box(x - 0.05, x + 0.05, 0, W * 0.82, H, z - 0.01, tones[(i + 1) % 3])
  })
  const bridge = ulcv ? -0.04 : -0.44
  b.box(bridge - 0.03, bridge + 0.03, -W * 0.9, W * 0.9, H, H + 0.12, 'house')
  return b.done()
}

function bulk(): Mesh {
  const b = new Builder()
  b.hull(W * 1.08, H, 0.3)
  for (const x of [-0.27, -0.15, -0.03, 0.09, 0.21])
    b.box(x - 0.04, x + 0.04, -W * 0.6, W * 0.6, H, H + 0.018, 'dark')
  b.box(-0.5, -0.38, -W * 0.85, W * 0.85, H, H + 0.09, 'house')
  return b.done()
}

function generalCargo(): Mesh {
  const b = new Builder()
  b.hull(W, H, 0.3)
  for (const x of [-0.12, 0.14]) b.box(x - 0.07, x + 0.07, -W * 0.6, W * 0.6, H, H + 0.02, 'dark')
  for (const x of [-0.24, 0.0, 0.26]) {
    b.box(x - 0.008, x + 0.008, -0.008, 0.008, H, H + 0.12, 'accent')
    b.box(x, x + 0.1, -0.005, 0.005, H + 0.1, H + 0.11, 'accent')
  }
  b.box(-0.5, -0.38, -W * 0.85, W * 0.85, H, H + 0.09, 'house')
  return b.done()
}

function plain(): Mesh {
  const b = new Builder()
  b.hull(W, H)
  b.box(-0.5, -0.38, -W * 0.85, W * 0.85, H, H + 0.08, 'house')
  return b.done()
}

const MODELS: Record<Category | 'unclassified', Mesh> = {
  tanker_crude: tanker(),
  tanker_product: tanker(),
  tanker: tanker(),
  gas_lng: lng(),
  gas_lpg: lpg(),
  container_ulcv: container(true),
  container: container(false),
  bulk: bulk(),
  general_cargo: generalCargo(),
  cargo: plain(),
  other: plain(),
  unclassified: plain(),
}

export function shipModel(c: Category | null): Mesh {
  return MODELS[c ?? 'unclassified']
}

/** Puerto: base hexagonal y una torre (escala 1 = alto). */
export const PORT_MODEL: Mesh = (() => {
  const b = new Builder()
  b.prism(0, 0, 0, 0.5, 0.12, 6, 'dark')
  b.prism(0, 0, 0.12, 0.16, 0.9, 6, 'hull')
  b.prism(0, 0, 1.02, 0.3, 0.12, 6, 'accent')
  return b.done()
})()

/** Paso estrecho: una compuerta (dos torres y un dintel). */
export const GATE_MODEL: Mesh = (() => {
  const b = new Builder()
  b.box(-0.12, 0.12, -0.6, -0.36, 0, 0.9, 'hull')
  b.box(-0.12, 0.12, 0.36, 0.6, 0, 0.9, 'hull')
  b.box(-0.14, 0.14, -0.66, 0.66, 0.9, 1.08, 'accent')
  return b.done()
})()

/** Tono de una cara según el color base de la pieza. */
export function toneColor(
  tone: Tone,
  base: string,
  c: { c1: string; c2: string; c3: string },
): string {
  switch (tone) {
    case 'hull':
      return base
    case 'deck':
      return mix(base, '#1b1f26', 0.45)
    case 'house':
      return '#e9edf2'
    case 'accent':
      return mix(base, '#ffffff', 0.35)
    case 'dome':
      return mix(base, '#ffffff', 0.55)
    case 'dark':
      return '#2a3039'
    default:
      return c[tone]
  }
}

/** Mezcla lineal de dos colores #rrggbb. */
export function mix(a: string, b: string, t: number): string {
  const pa = parseInt(a.slice(1), 16)
  const pb = parseInt(b.slice(1), 16)
  const ch = (p: number, s: number) => (p >> s) & 255
  const m = (s: number) => Math.round(ch(pa, s) * (1 - t) + ch(pb, s) * t)
  return `#${((1 << 24) | (m(16) << 16) | (m(8) << 8) | m(0)).toString(16).slice(1)}`
}

/** Aclara u oscurece un color #rrggbb por un factor de luz (0 a ~1.3). */
export function shade(c: string, k: number): string {
  const p = parseInt(c.slice(1), 16)
  const f = (s: number) => Math.max(0, Math.min(255, Math.round(((p >> s) & 255) * k)))
  return `#${((1 << 24) | (f(16) << 16) | (f(8) << 8) | f(0)).toString(16).slice(1)}`
}

export function vesselColor(v: AisVessel): string {
  return v.category ? CATEGORY_STYLE[v.category].color : UNCLASSIFIED.color
}

/** Proa si la hay; si no, rumbo sobre el fondo; si no, null (se dibuja un punto). */
export function vesselHeading(v: AisVessel): number | null {
  return v.heading ?? v.cog ?? null
}

/** Filtros de la leyenda: las categorías y «sin clasificar». */
export type Filter = Category | 'unclassified'
export const FILTERS: readonly Filter[] = [...CATEGORIES, 'unclassified']
export const styleOf = (f: Filter) => (f === 'unclassified' ? UNCLASSIFIED : CATEGORY_STYLE[f])
