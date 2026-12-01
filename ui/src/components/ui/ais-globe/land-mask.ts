/**
 * Máscara de tierra en alta definición para el globo AIS (#1035): los continentes de Natural Earth
 * 1:50m (paquete `world-atlas`, dominio público) se pintan una vez en un raster equirectangular de
 * 4096 × 2048 y se leen con interpolación bilineal. Se carga aparte (import dinámico) para no
 * pesar en el resto de la terminal. Sin canvas (tests en jsdom) queda la máscara simplificada de
 * `route-globe-utils/land`. Solo dibujo: no mide distancias ni ubica puertos.
 */
import { isLand } from '../route-globe-utils/land'

export type LandMask = { sample: (lon: number, lat: number) => number; hd: boolean }

type Topology = {
  transform?: { scale: [number, number]; translate: [number, number] }
  arcs: [number, number][][]
  objects: Record<string, { geometries: { type: string; arcs: number[][][] | number[][] }[] }>
}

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

function polygons(t: Topology): [number, number][][][] {
  const arcs = decodeArcs(t)
  const out: [number, number][][][] = []
  for (const obj of Object.values(t.objects)) {
    for (const g of obj.geometries) {
      if (g.type === 'Polygon') out.push((g.arcs as number[][]).map((r) => ring(arcs, r)))
      else if (g.type === 'MultiPolygon')
        for (const p of g.arcs as number[][][]) out.push(p.map((r) => ring(arcs, r)))
    }
  }
  return out
}

/** La máscara simplificada embebida (sin canvas o mientras carga la de alta definición). */
export const coarseMask: LandMask = { sample: (lon, lat) => (isLand(lon, lat) ? 1 : 0), hd: false }

function rasterize(t: Topology): LandMask | null {
  if (typeof document === 'undefined') return null
  const cv = document.createElement('canvas')
  cv.width = W
  cv.height = H
  const ctx = cv.getContext('2d', { willReadFrequently: true })
  if (!ctx) return null
  ctx.fillStyle = '#fff'
  for (const poly of polygons(t)) {
    ctx.beginPath()
    for (const r of poly) {
      r.forEach(([lon, lat], i) => {
        const x = ((lon + 180) / 360) * W
        const y = ((90 - lat) / 180) * H
        if (i === 0) ctx.moveTo(x, y)
        else ctx.lineTo(x, y)
      })
      ctx.closePath()
    }
    ctx.fill('evenodd')
  }
  const data = ctx.getImageData(0, 0, W, H).data
  const alpha = new Uint8Array(W * H)
  for (let i = 0; i < alpha.length; i++) alpha[i] = data[i * 4 + 3]
  const at = (x: number, y: number) => alpha[(y < 0 ? 0 : y >= H ? H - 1 : y) * W + ((x + W) % W)]
  return {
    hd: true,
    sample(lon, lat) {
      const fx = ((lon + 180) / 360) * W - 0.5
      const fy = ((90 - lat) / 180) * H - 0.5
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
    },
  }
}

let pending: Promise<LandMask> | null = null

/** La máscara de alta definición (una sola vez); si no se puede, la simplificada. */
export function loadLandMask(): Promise<LandMask> {
  pending ??= import('world-atlas/land-50m.json')
    .then((m) => rasterize((m.default ?? m) as unknown as Topology) ?? coarseMask)
    .catch(() => coarseMask)
  return pending
}
