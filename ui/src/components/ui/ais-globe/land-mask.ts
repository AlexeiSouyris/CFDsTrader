/**
 * Máscara de tierra del globo AIS (#1035, #1077). Lejos: los continentes de Natural Earth 1:50m
 * (paquete `world-atlas`, dominio público) pintados una vez en un raster equirectangular de
 * 4096 × 2048. Cerca (zoom alto): la costa 1:10m, cargada aparte (import dinámico, solo al
 * acercarse) y pintada solo para la región a la vista, con la resolución de la pantalla. Cada
 * máscara trae también una versión desenfocada (`shelf`): cerca de la costa vale entre 0 y 1, y
 * se usa para el tono del agua poco profunda y el relieve suave de la tierra. Se lee con
 * interpolación bilineal. Sin canvas (tests en jsdom) queda la máscara simplificada de
 * `route-globe-utils/land`. Solo dibujo: no mide distancias ni ubica puertos.
 */
import { isLand, LAND } from '../route-globe-utils/land'

export type Sampler = (lon: number, lat: number) => number

export type LandMask = {
  /** 1 tierra, 0 agua; valores intermedios en el borde (bilineal). */
  sample: Sampler
  /** Tierra desenfocada (~20 km): cerca de la costa, entre 0 y 1. */
  shelf: Sampler
  hd: boolean
  /** Región que cubre en detalle [oeste, sur, este, norte], o null si es global. */
  bbox: Bbox | null
}

export type Bbox = readonly [number, number, number, number]

type Topology = {
  transform?: { scale: [number, number]; translate: [number, number] }
  arcs: [number, number][][]
  objects: Record<string, { geometries: { type: string; arcs: number[][][] | number[][] }[] }>
}

type Poly = { rings: [number, number][][]; bbox: Bbox }

const W = 4096
const H = 2048

/** Decodifica los arcos de un TopoJSON (cuantizado y delta) a [lon, lat]. */
export function decodeArcs(t: Topology): [number, number][][] {
  const [sx, sy] = t.transform?.scale ?? [1, 1]
  const [tx, ty] = t.transform?.translate ?? [0, 0]
  return t.arcs.map((arc) => {
    let x = 0
    let y = 0
    return arc.map(([dx, dy]) => {
      if (t.transform) {
        x += dx
        y += dy
        return [x * sx + tx, y * sy + ty] as [number, number]
      }
      return [dx, dy] as [number, number]
    })
  })
}

/** Un anillo a partir de índices de arcos (negativo = arco al revés, `~i`). */
export function ring(arcs: [number, number][][], idx: number[]): [number, number][] {
  const out: [number, number][] = []
  for (const i of idx) {
    const a = i >= 0 ? arcs[i] : [...arcs[~i]].reverse()
    out.push(...(out.length ? a.slice(1) : a))
  }
  return out
}

function polygons(t: Topology): Poly[] {
  const arcs = decodeArcs(t)
  const out: Poly[] = []
  const add = (rings: [number, number][][]) => {
    let w = 180
    let s = 90
    let e = -180
    let n = -90
    for (const [lon, lat] of rings[0] ?? []) {
      if (lon < w) w = lon
      if (lon > e) e = lon
      if (lat < s) s = lat
      if (lat > n) n = lat
    }
    out.push({ rings, bbox: [w, s, e, n] })
  }
  for (const obj of Object.values(t.objects)) {
    for (const g of obj.geometries) {
      if (g.type === 'Polygon') add((g.arcs as number[][]).map((r) => ring(arcs, r)))
      else if (g.type === 'MultiPolygon')
        for (const p of g.arcs as number[][][]) add(p.map((r) => ring(arcs, r)))
    }
  }
  return out
}

const coarse: Sampler = (lon, lat) => (isLand(lon, lat) ? 1 : 0)

/** La máscara simplificada embebida (sin canvas o mientras carga la de alta definición). */
export const coarseMask: LandMask = { sample: coarse, shelf: coarse, hd: false, bbox: null }

/** Lector bilineal de un canal alfa de `w` × `h` que cubre `bbox`. */
export function bilinear(
  alpha: Uint8Array,
  w: number,
  h: number,
  bbox: Bbox,
  wrap: boolean,
): Sampler {
  const [west, south, east, north] = bbox
  const kx = w / (east - west)
  const ky = h / (north - south)
  const at = (x: number, y: number) =>
    alpha[
      (y < 0 ? 0 : y >= h ? h - 1 : y) * w + (wrap ? (x + w) % w : x < 0 ? 0 : x >= w ? w - 1 : x)
    ]
  return (lon, lat) => {
    const fx = (lon - west) * kx - 0.5
    const fy = (north - lat) * ky - 0.5
    const x0 = Math.floor(fx)
    const y0 = Math.floor(fy)
    const u = fx - x0
    const v = fy - y0
    const a =
      at(x0, y0) * (1 - u) * (1 - v) +
      at(x0 + 1, y0) * u * (1 - v) +
      at(x0, y0 + 1) * (1 - u) * v +
      at(x0 + 1, y0 + 1) * u * v
    return a / 255
  }
}

/** Pinta los polígonos que tocan `bbox` en un raster de `w` × `h`; null sin canvas. */
function rasterize(
  polys: readonly Poly[],
  bbox: Bbox,
  w: number,
  h: number,
  blurPx: number,
): { alpha: Uint8Array; shelf: Uint8Array } | null {
  if (typeof document === 'undefined') return null
  const cv = document.createElement('canvas')
  cv.width = w
  cv.height = h
  const ctx = cv.getContext('2d', { willReadFrequently: true })
  if (!ctx) return null
  const [west, south, east, north] = bbox
  const kx = w / (east - west)
  const ky = h / (north - south)
  ctx.fillStyle = '#fff'
  for (const p of polys) {
    const [pw, ps, pe, pn] = p.bbox
    if (pe < west || pw > east || pn < south || ps > north) continue
    ctx.beginPath()
    for (const r of p.rings) {
      r.forEach(([lon, lat], i) => {
        const x = (lon - west) * kx
        const y = (north - lat) * ky
        if (i === 0) ctx.moveTo(x, y)
        else ctx.lineTo(x, y)
      })
      ctx.closePath()
    }
    ctx.fill('evenodd')
  }
  const alpha = readAlpha(ctx, w, h)
  // La versión desenfocada, con el filtro del canvas (si no lo hay, queda la nítida).
  let shelf = alpha
  const bc = document.createElement('canvas')
  bc.width = w
  bc.height = h
  const bctx = bc.getContext('2d', { willReadFrequently: true })
  if (bctx && 'filter' in bctx) {
    bctx.filter = `blur(${blurPx}px)`
    bctx.drawImage(cv, 0, 0)
    shelf = readAlpha(bctx, w, h)
  }
  return { alpha, shelf }
}

function readAlpha(ctx: CanvasRenderingContext2D, w: number, h: number): Uint8Array {
  const data = ctx.getImageData(0, 0, w, h).data
  const out = new Uint8Array(w * h)
  for (let i = 0; i < out.length; i++) out[i] = data[i * 4 + 3]
  return out
}

let coarseFast: LandMask | null = null

/**
 * La máscara simplificada pintada una vez en un raster chico (canvas) y leída con bilineal: la
 * misma tierra que `coarseMask`, pero sin un punto-en-polígono por píxel (~20 µs cada uno, que
 * con el globo entero trababa la página varios segundos mientras cargaba la de alta definición).
 * Sin canvas, `coarseMask`.
 */
export function fastCoarseMask(): LandMask {
  if (coarseFast) return coarseFast
  const world: Bbox = [-180, -90, 180, 90]
  // Un solo trazado par/impar, así los mares cerrados (Caspio, Negro) quedan como agujeros.
  const all: Poly = { rings: LAND.map((r) => r.map(([lon, lat]) => [lon, lat])), bbox: world }
  const r = rasterize([all], world, 1024, 512, 1.5)
  coarseFast = r
    ? {
        hd: false,
        bbox: null,
        sample: bilinear(r.alpha, 1024, 512, world, true),
        shelf: bilinear(r.shelf, 1024, 512, world, true),
      }
    : coarseMask
  return coarseFast
}

let pending: Promise<LandMask> | null = null

/** La máscara global de alta definición (una sola vez); si no se puede, la simplificada. */
export function loadLandMask(): Promise<LandMask> {
  pending ??= import('world-atlas/land-50m.json')
    .then((m) => {
      const polys = polygons((m.default ?? m) as unknown as Topology)
      const world: Bbox = [-180, -90, 180, 90]
      const r = rasterize(polys, world, W, H, 2.5)
      if (!r) return fastCoarseMask()
      return {
        hd: true,
        bbox: null,
        sample: bilinear(r.alpha, W, H, world, true),
        shelf: bilinear(r.shelf, W, H, world, true),
      } satisfies LandMask
    })
    .catch(() => fastCoarseMask())
  return pending
}

let detail: Promise<Poly[] | null> | null = null

/** Los polígonos de la costa 1:10m (~3 MB, solo al acercarse; una sola vez). */
function loadDetailPolys(): Promise<Poly[] | null> {
  detail ??= import('world-atlas/land-10m.json')
    .then((m) => polygons((m.default ?? m) as unknown as Topology))
    .catch(() => null)
  return detail
}

/**
 * La costa 1:10m para la región `bbox`, con `pxPerDeg` píxeles por grado (tope 2048 por lado).
 * null si no hay canvas o no cargó.
 */
export async function loadDetailMask(bbox: Bbox, pxPerDeg: number): Promise<LandMask | null> {
  const polys = await loadDetailPolys()
  if (!polys) return null
  const [west, south, east, north] = bbox
  const w = Math.max(64, Math.min(2048, Math.round((east - west) * pxPerDeg)))
  const h = Math.max(64, Math.min(2048, Math.round((north - south) * pxPerDeg)))
  // Desenfoque de ~20 km en píxeles del raster.
  const blur = Math.max(1.5, Math.min(24, (0.18 * h) / (north - south)))
  const r = rasterize(polys, bbox, w, h, blur)
  if (!r) return null
  return {
    hd: true,
    bbox,
    sample: bilinear(r.alpha, w, h, bbox, false),
    shelf: bilinear(r.shelf, w, h, bbox, false),
  }
}

/** Detalle donde lo hay y la global en el resto. */
export function withDetail(global: LandMask, region: LandMask | null): LandMask {
  if (!region?.bbox) return global
  const [w, s, e, n] = region.bbox
  const inside = (lon: number, lat: number) => lon >= w && lon <= e && lat >= s && lat <= n
  return {
    hd: true,
    bbox: region.bbox,
    sample: (lon, lat) => (inside(lon, lat) ? region.sample(lon, lat) : global.sample(lon, lat)),
    shelf: (lon, lat) => (inside(lon, lat) ? region.shelf(lon, lat) : global.shelf(lon, lat)),
  }
}

/**
 * Corta un trayecto donde un tramo cruza tierra (un hueco en los datos: no se une a ciegas).
 * Los puntos [lat, lon] pueden estar en tierra (un muelle): solo cuenta la tierra a más de
 * `edgeDeg` grados de las puntas de cada tramo. Devuelve las partes continuas.
 */
export function splitOnLand(
  pts: readonly (readonly [number, number])[],
  sample: Sampler,
  stepDeg = 0.02,
  edgeDeg = 0.04,
): [number, number][][] {
  const out: [number, number][][] = []
  let cur: [number, number][] = []
  for (let i = 0; i < pts.length; i++) {
    const p: [number, number] = [pts[i][0], pts[i][1]]
    if (i > 0 && crossesLand(pts[i - 1], p, sample, stepDeg, edgeDeg)) {
      if (cur.length > 1) out.push(cur)
      cur = []
    }
    cur.push(p)
  }
  if (cur.length > 1) out.push(cur)
  return out
}

function crossesLand(
  a: readonly [number, number],
  b: readonly [number, number],
  sample: Sampler,
  stepDeg: number,
  edgeDeg: number,
): boolean {
  const len = Math.hypot(b[0] - a[0], b[1] - a[1])
  const n = Math.ceil(len / stepDeg)
  for (let s = 1; s < n; s++) {
    const t = s / n
    if (Math.min(t, 1 - t) * len < edgeDeg) continue
    if (sample(a[1] + (b[1] - a[1]) * t, a[0] + (b[0] - a[0]) * t) >= 0.5) return true
  }
  return false
}
