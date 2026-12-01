/**
 * Globo AIS de Energía (#1035, #1077): superficie realista calculada píxel a píxel (Natural Earth
 * 1:50m lejos, costa 1:10m al acercarse), zoom (rueda, pellizco, botones y teclas + y −), giro con
 * arrastre o flechas. Buques como íconos planos por categoría orientados por la proa (o el rumbo
 * sobre el fondo), de tamaño fijo en pantalla y en su posición AIS exacta; puertos y pasos
 * estrechos como marcadores discretos (el color del paso es su estado según el AIS). Clic en un
 * buque: lo elige. Rutas: lo pasado continuo y cortado donde un tramo cruzaría tierra (hueco de
 * datos), lo estimado punteado (el gateway ya lo calcula por agua). Solo dibuja lo que manda el
 * motor. Capa opcional de calor: la presencia diaria de Global Fishing Watch por celda (#1107),
 * con la intensidad que manda el gateway (horas de la celda frente al máximo).
 */
import { Minus, Plus, RotateCcw } from 'lucide-react'
import { useEffect, useRef, useState, useSyncExternalStore } from 'react'

import type { AisPort, AisVessel, ChokepointState, GatewayAisTrack } from '@/lib/ais-contracts'
import { cn } from '@/lib/utils'
import { prefersReducedMotion } from '@/lib/reduced-motion'

import {
  fastCoarseMask,
  loadDetailMask,
  loadLandMask,
  splitOnLand,
  withDetail,
  type Bbox,
  type LandMask,
} from './land-mask'
import {
  PALETTE,
  drawGate,
  drawLand,
  drawPath,
  drawPort,
  drawShip,
  projectV,
  unproject,
  type View,
} from './render'
import {
  CATEGORY_STYLE,
  PORT_COLOR,
  STATE_STYLE,
  UNCLASSIFIED,
  vesselColor,
  vesselHeading,
} from './styles'
import { toVec } from '../route-globe-utils/globe'

/** Capa de calor de presencia (Global Fishing Watch, `gateway_chokepoint_presence.v1`). */
export type GlobePresence = {
  cells: readonly { lat: number; lon: number; hours: number }[]
  cellDeg: number
  hoursMax: number
}

/** Un hueco de AIS (flota oscura, #1120): dónde se lo vio por última vez y dónde reapareció. */
export type GlobeGap = {
  id: string
  name: string
  note: string
  from: { lat: number; lon: number }
  to: { lat: number; lon: number }
}

/** Color de los huecos de AIS: ámbar, distinto de las categorías de buques. */
const GAP_COLOR = '#e8a33d'

export type GlobeChokepoint = {
  id: string
  name: string
  lat: number
  lon: number
  state: ChokepointState
  /** Color del rombo en vez del de su estado (opción «color por ITC», #1119). */
  color?: string
  /** Texto del cartel en vez de «según AIS: …». */
  note?: string
}

type Props = {
  vessels: readonly AisVessel[]
  ports: readonly AisPort[]
  chokepoints: readonly GlobeChokepoint[]
  /** Trayectos a dibujar (el elegido y, si se pidió, los de todos). */
  tracks: ReadonlyMap<string, GatewayAisTrack>
  selected: string | null
  onSelect: (mmsi: string | null) => void
  /** Hora de referencia para atenuar posiciones viejas (ms). */
  now: number
  /** Capa de calor de presencia; null o ausente = apagada. */
  presence?: GlobePresence | null
  /** Capa de huecos de AIS; null o ausente = apagada. */
  gaps?: readonly GlobeGap[] | null
  label: string
  motion?: 'full' | 'reduced'
  className?: string
  /**
   * Id del paso estrecho a centrar (`chokepoint6`), por ejemplo desde el código `ORMUZ` de la
   * paleta (#1114). Se centra al cambiar el id o al llegar el paso; `seq` vuelve a centrar el mismo.
   */
  focus?: { id: string; seq: number } | null
}

/** Zoom al centrar un paso estrecho: se ve la región, no solo el punto. */
const GATE_ZOOM = 6

const RAD = Math.PI / 180
const ZOOM_MIN = 1
const ZOOM_MAX = 48
const TILT_MAX = 1.25
/** Desde este zoom se carga la costa 1:10m de la región a la vista. */
const DETAIL_ZOOM = 3
const START = { lon: 54, lat: 22 }

function subscribeReduced(on: () => void): () => void {
  const mq = window.matchMedia?.('(prefers-reduced-motion: reduce)')
  mq?.addEventListener?.('change', on)
  return () => mq?.removeEventListener?.('change', on)
}

type Hit = {
  kind: 'ship' | 'port' | 'gate' | 'gap'
  id: string
  x: number
  y: number
  name: string
  note?: string
}

export function AisGlobe({
  vessels,
  ports,
  chokepoints,
  tracks,
  selected,
  onSelect,
  now,
  presence = null,
  gaps = null,
  label,
  motion,
  className,
  focus,
}: Props) {
  const wrap = useRef<HTMLDivElement>(null)
  const landCv = useRef<HTMLCanvasElement>(null)
  const topCv = useRef<HTMLCanvasElement>(null)
  const systemReduced = useSyncExternalStore(subscribeReduced, prefersReducedMotion, () => false)
  const reduced = motion === undefined ? systemReduced : motion === 'reduced'
  const [tip, setTip] = useState<Hit | null>(null)
  const [hd, setHd] = useState(false)
  const view = useRef({ yaw: -START.lon * RAD, tilt: START.lat * RAD, zoom: 1.25 })
  const api = useRef<{
    redraw: () => void
    zoomBy: (k: number) => void
    reset: () => void
    focus: (lon: number, lat: number, zoom?: number) => void
  }>(null)
  const data = useRef({ vessels, ports, chokepoints, tracks, selected, now, presence, gaps })
  const select = useRef(onSelect)

  useEffect(() => {
    const el = wrap.current
    const lc = landCv.current
    const tc = topCv.current
    if (!el || !lc || !tc) return
    const lctx = lc.getContext('2d')
    const ctx = tc.getContext('2d')
    if (!lctx || !ctx) return
    let globalMask: LandMask = fastCoarseMask()
    let mask: LandMask = globalMask
    let region: { box: Bbox; pxPerDeg: number } | null = null
    let detailTimer = 0
    let detailSeq = 0
    let idleTimer = 0
    let coarse = false
    const split = new WeakMap<object, { mask: LandMask; parts: [number, number][][] }>()
    let alive = true
    let w = 0
    let h = 0
    let dpr = 1
    let landDirty = true
    let raf = 0
    let clock = 0
    let last = 0
    let hits: Hit[] = []
    let drag: { x: number; y: number; moved: number } | null = null
    const pointers = new Map<number, { x: number; y: number }>()
    let pinch: number | null = null

    void loadLandMask().then((m) => {
      if (!alive) return
      globalMask = m
      mask = m
      setHd(m.hd)
      landDirty = true
      schedule()
      wantDetail()
    })

    // Región a la vista (lon/lat) muestreando la pantalla; null si es muy grande.
    const visibleBox = (): Bbox | null => {
      const g = geom()
      let west = 180
      let south = 90
      let east = -180
      let north = -90
      let hit = 0
      for (let i = 0; i <= 8; i++)
        for (let j = 0; j <= 8; j++) {
          const p = unproject((w * i) / 8, (h * j) / 8, g)
          if (!p) continue
          hit++
          west = Math.min(west, p.lon)
          east = Math.max(east, p.lon)
          south = Math.min(south, p.lat)
          north = Math.max(north, p.lat)
        }
      if (hit < 4 || east - west > 70 || north - south > 50) return null
      const mx = (east - west) * 0.3
      const my = (north - south) * 0.3
      return [
        Math.max(-180, west - mx),
        Math.max(-85, south - my),
        Math.min(180, east + mx),
        Math.min(85, north + my),
      ]
    }
    // Costa 1:10m al acercarse: se pinta de nuevo si la vista sale de la región o pide más
    // resolución que la que tiene.
    const wantDetail = () => {
      window.clearTimeout(detailTimer)
      if (!globalMask.hd || view.current.zoom < DETAIL_ZOOM) return
      detailTimer = window.setTimeout(() => {
        const box = visibleBox()
        if (!box) return
        const need = geom().r * dpr * RAD * 1.2
        const cur = region
        const inside =
          cur !== null &&
          box[0] >= cur.box[0] &&
          box[1] >= cur.box[1] &&
          box[2] <= cur.box[2] &&
          box[3] <= cur.box[3]
        if (inside && cur.pxPerDeg >= need * 0.8) return
        const seq = ++detailSeq
        void loadDetailMask(box, need).then((m) => {
          if (!alive || seq !== detailSeq || !m) return
          region = { box, pxPerDeg: need }
          mask = withDetail(globalMask, m)
          landDirty = true
          schedule()
        })
      }, 220)
    }

    const geom = (): View => {
      const v = view.current
      return { cx: w / 2, cy: h / 2, r: Math.min(w, h) * 0.46 * v.zoom, yaw: v.yaw, tilt: v.tilt }
    }

    const drawLandLayer = () => {
      const g = geom()
      const img = lctx.createImageData(lc.width, lc.height)
      drawLand(img, g, dpr, mask, coarse ? Math.max(2, Math.round(dpr * 2)) : 1)
      lctx.putImageData(img, 0, 0)
      landDirty = false
    }
    // El trayecto guardado, cortado donde un tramo cruza tierra (con la máscara a la vista).
    const pastParts = (t: GatewayAisTrack): [number, number][][] => {
      const hit = split.get(t)
      if (hit && hit.mask === mask) return hit.parts
      const parts = splitOnLand(
        t.past.map((p) => [p.lat, p.lon] as const),
        mask.sample,
      )
      split.set(t, { mask, parts })
      return parts
    }

    const drawTop = () => {
      const g = geom()
      const d = data.current
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
      ctx.clearRect(0, 0, w, h)
      // Halo del borde.
      if (g.r < Math.hypot(w, h)) {
        const grad = ctx.createRadialGradient(g.cx, g.cy, g.r * 0.98, g.cx, g.cy, g.r * 1.06)
        grad.addColorStop(0, 'rgba(150,190,225,0.16)')
        grad.addColorStop(1, 'rgba(150,190,225,0)')
        ctx.fillStyle = grad
        ctx.beginPath()
        ctx.arc(g.cx, g.cy, g.r * 1.06, 0, Math.PI * 2)
        ctx.fill()
      }
      const z = view.current.zoom
      hits = []
      // Calor de presencia (GFW): cada celda como un cuadrilátero proyectado, más opaco con más
      // horas (escala logarítmica frente al máximo que manda el gateway).
      if (d.presence && d.presence.hoursMax > 0) {
        const half = d.presence.cellDeg / 2
        const top = Math.log1p(d.presence.hoursMax)
        for (const c of d.presence.cells) {
          const corners = [
            [c.lon - half, c.lat - half],
            [c.lon + half, c.lat - half],
            [c.lon + half, c.lat + half],
            [c.lon - half, c.lat + half],
          ].map(([lon, lat]) => projectV(toVec(lon, lat), g))
          if (corners.some((p) => p.z <= 0.02)) continue
          const k = Math.log1p(c.hours) / top
          ctx.fillStyle = presenceColor(k)
          ctx.beginPath()
          ctx.moveTo(corners[0].x, corners[0].y)
          for (const p of corners.slice(1)) ctx.lineTo(p.x, p.y)
          ctx.closePath()
          ctx.fill()
        }
      }
      // Rutas: lo guardado continuo (cortado en los huecos), lo estimado punteado.
      for (const [mmsi, t] of d.tracks) {
        const v = d.vessels.find((x) => x.mmsi === mmsi)
        const color = v ? vesselColor(v) : UNCLASSIFIED.color
        const sel = mmsi === d.selected
        for (const part of pastParts(t))
          drawPath(ctx, part, g, { color, width: sel ? 2.2 : 1.2, alpha: sel ? 0.95 : 0.55 })
        if (t.predicted) {
          const mid = drawPath(ctx, t.predicted.points, g, {
            color: '#e8ecf1',
            width: sel ? 1.5 : 1,
            dash: [5, 4],
            alpha: sel ? 0.85 : 0.4,
          })
          if (sel && mid) {
            ctx.font = '600 10.5px ui-sans-serif, system-ui'
            const text = 'ruta estimada'
            const tw = ctx.measureText(text).width
            ctx.fillStyle = 'rgba(8,12,18,0.8)'
            ctx.fillRect(mid.x + 6, mid.y - 9, tw + 8, 15)
            ctx.fillStyle = '#e8ecf1'
            ctx.fillText(text, mid.x + 10, mid.y + 2)
          }
        }
      }
      // Huecos de AIS: aro hueco donde se lo vio por última vez, línea punteada hasta donde
      // reapareció (no es la ruta: no se sabe por dónde fue).
      for (const gp of d.gaps ?? []) {
        drawPath(
          ctx,
          [
            [gp.from.lat, gp.from.lon],
            [gp.to.lat, gp.to.lon],
          ],
          g,
          { color: GAP_COLOR, width: 1.2, dash: [3, 3], alpha: 0.8 },
        )
        const s = projectV(toVec(gp.from.lon, gp.from.lat), g)
        if (s.z <= 0.02) continue
        ctx.strokeStyle = GAP_COLOR
        ctx.lineWidth = 1.6
        ctx.beginPath()
        ctx.arc(s.x, s.y, z >= 6 ? 6 : 4.5, 0, Math.PI * 2)
        ctx.stroke()
        hits.push({ kind: 'gap', id: gp.id, x: s.x, y: s.y, name: gp.name, note: gp.note })
      }
      // Puertos: punto chico con aro.
      const portSize = z >= 6 ? 3.6 : z >= 2.5 ? 3 : 2.4
      for (const p of d.ports) {
        const s = projectV(toVec(p.lon, p.lat), g)
        if (s.z <= 0.02) continue
        drawPort(ctx, s.x, s.y, PORT_COLOR[p.kinds[0]] ?? '#c9ced6', portSize)
        hits.push({
          kind: 'port',
          id: p.id,
          x: s.x,
          y: s.y,
          name: p.name,
          note: `puerto · ${p.kinds.join(', ')}`,
        })
        if (z >= 5) label2(ctx, p.name, s.x + 6, s.y + 3, '#d6d2c6')
      }
      // Pasos estrechos: rombo del color de su estado; pulso tenue si no es normal.
      const gateSize = z >= 6 ? 7 : 5.5
      for (const c of d.chokepoints) {
        const color = c.color ?? STATE_STYLE[c.state].color
        const s = projectV(toVec(c.lon, c.lat), g)
        if (s.z <= 0.02) continue
        if (c.state === 'reducido' || c.state === 'casi_cerrado') {
          const q = reduced ? 0.5 : (clock % 2) / 2
          ctx.globalAlpha = reduced ? 0.5 : 0.7 * (1 - q)
          ctx.strokeStyle = color
          ctx.lineWidth = 1.2
          ctx.beginPath()
          ctx.arc(s.x, s.y, gateSize * (1.2 + q * 1.4), 0, Math.PI * 2)
          ctx.stroke()
          ctx.globalAlpha = 1
        }
        drawGate(ctx, s.x, s.y, color, gateSize)
        hits.push({
          kind: 'gate',
          id: c.id,
          x: s.x,
          y: s.y,
          name: c.name,
          note: c.note ?? `según AIS: ${STATE_STYLE[c.state].label}`,
        })
        label2(ctx, c.name, s.x + gateSize + 4, s.y - gateSize * 0.6, '#ece8dc')
      }
      // Buques: ícono plano de tamaño fijo en pantalla, en su posición AIS exacta.
      const size = z < 2 ? 10 : z < 6 ? 12 : 14
      const list = d.vessels
        .map((v) => ({ v, s: projectV(toVec(v.lon, v.lat), g) }))
        .filter((x) => x.s.z > 0.02)
        .sort((a, b) => a.s.z - b.s.z)
      for (const { v, s } of list) {
        const age = (d.now - Date.parse(v.available_at)) / 60_000
        const lenK = v.length_m ? Math.max(0.85, Math.min(1.2, Math.sqrt(v.length_m / 250))) : 1
        const sel = v.mmsi === d.selected
        drawShip(
          ctx,
          {
            lon: v.lon,
            lat: v.lat,
            heading: vesselHeading(v),
            size: size * lenK,
            color: vesselColor(v),
            alpha: age > 30 ? 0.5 : 1,
            selected: sel,
          },
          g,
        )
        hits.push({
          kind: 'ship',
          id: v.mmsi,
          x: s.x,
          y: s.y,
          name: v.name ?? `MMSI ${v.mmsi}`,
          note: v.category ? CATEGORY_STYLE[v.category].label : UNCLASSIFIED.label,
        })
        if (sel) {
          const q = reduced ? 0.4 : (clock % 1.6) / 1.6
          ctx.strokeStyle = '#ffffff'
          ctx.globalAlpha = reduced ? 0.8 : 0.9 - q * 0.7
          ctx.lineWidth = 1.2
          ctx.beginPath()
          ctx.arc(s.x, s.y, size * 0.85 + q * 6, 0, Math.PI * 2)
          ctx.stroke()
          ctx.globalAlpha = 1
          label2(ctx, v.name ?? v.mmsi, s.x + size + 4, s.y - 4, '#ffffff')
        }
      }
    }

    const frame = (t: number) => {
      raf = 0
      clock += last === 0 ? 0 : Math.min(0.05, (t - last) / 1000)
      last = t
      if (landDirty) drawLandLayer()
      drawTop()
      const animate =
        !reduced &&
        (data.current.selected !== null ||
          data.current.chokepoints.some(
            (c) => c.state === 'reducido' || c.state === 'casi_cerrado',
          ))
      if (animate) schedule()
    }
    const schedule = () => {
      if (raf === 0 && alive && !document.hidden) raf = requestAnimationFrame(frame)
    }
    const redraw = (land = false) => {
      if (land) landDirty = true
      schedule()
    }
    // Mientras se mueve, la superficie en bloques (rápido); al quedarse quieta, nítida.
    const moving = () => {
      coarse = true
      redraw(true)
      window.clearTimeout(idleTimer)
      idleTimer = window.setTimeout(() => {
        coarse = false
        redraw(true)
        wantDetail()
      }, 140)
    }

    const resize = () => {
      const width = Math.round(el.clientWidth)
      const height = Math.round(el.clientHeight)
      if (width === 0 || height === 0) return
      dpr = Math.min(3, window.devicePixelRatio || 1)
      w = width
      h = height
      for (const cv of [lc, tc]) {
        cv.width = Math.round(w * dpr)
        cv.height = Math.round(h * dpr)
      }
      redraw(true)
    }
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(resize) : null
    ro?.observe(el)
    resize()

    const zoomAt = (k: number, x = w / 2, y = h / 2) => {
      const v = view.current
      const before = geom().r
      v.zoom = Math.max(ZOOM_MIN, Math.min(ZOOM_MAX, v.zoom * k))
      const after = geom().r
      const dx = x - w / 2
      const dy = y - h / 2
      v.yaw += dx * (1 / before - 1 / after)
      v.tilt = Math.max(-TILT_MAX, Math.min(TILT_MAX, v.tilt - dy * (1 / before - 1 / after)))
      moving()
    }
    api.current = {
      redraw: () => redraw(false),
      zoomBy: (k) => zoomAt(k),
      reset: () => {
        view.current = { yaw: -START.lon * RAD, tilt: START.lat * RAD, zoom: 1.25 }
        redraw(true)
      },
      focus: (lon, lat, zoom = 8) => {
        const v = view.current
        view.current = { yaw: -lon * RAD, tilt: lat * RAD, zoom: Math.max(v.zoom, zoom) }
        redraw(true)
        wantDetail()
      },
    }

    const local = (e: PointerEvent | WheelEvent) => {
      const r = tc.getBoundingClientRect()
      return { x: e.clientX - r.left, y: e.clientY - r.top }
    }
    const nearest = (p: { x: number; y: number }): Hit | null => {
      let best: Hit | null = null
      let bd = 16
      for (const hit of hits) {
        const dd = Math.hypot(hit.x - p.x, hit.y - p.y) - (hit.kind === 'ship' ? 2 : 0)
        if (dd < bd) {
          bd = dd
          best = hit
        }
      }
      return best
    }
    const onDown = (e: PointerEvent) => {
      const p = local(e)
      pointers.set(e.pointerId, p)
      tc.setPointerCapture?.(e.pointerId)
      if (pointers.size === 2) {
        const [a, b] = [...pointers.values()]
        pinch = Math.hypot(a.x - b.x, a.y - b.y)
        drag = null
      } else drag = { ...p, moved: 0 }
      setTip(null)
    }
    const onMove = (e: PointerEvent) => {
      const p = local(e)
      if (pointers.has(e.pointerId)) pointers.set(e.pointerId, p)
      if (pinch !== null && pointers.size === 2) {
        const [a, b] = [...pointers.values()]
        const dist = Math.hypot(a.x - b.x, a.y - b.y)
        if (pinch > 0) zoomAt(dist / pinch, (a.x + b.x) / 2, (a.y + b.y) / 2)
        pinch = dist
        return
      }
      if (drag) {
        const g = geom()
        const v = view.current
        v.yaw += (p.x - drag.x) / g.r
        v.tilt = Math.max(-TILT_MAX, Math.min(TILT_MAX, v.tilt + (p.y - drag.y) / g.r))
        drag = {
          x: p.x,
          y: p.y,
          moved: drag.moved + Math.abs(p.x - drag.x) + Math.abs(p.y - drag.y),
        }
        moving()
        return
      }
      setTip(nearest(p))
    }
    const onUp = (e: PointerEvent) => {
      pointers.delete(e.pointerId)
      tc.releasePointerCapture?.(e.pointerId)
      if (pointers.size < 2) pinch = null
      if (drag && drag.moved < 5) {
        const hit = nearest(local(e))
        if (hit?.kind === 'ship') select.current(hit.id)
        else if (!hit) select.current(null)
        else setTip(hit)
      }
      drag = null
    }
    const onWheel = (e: WheelEvent) => {
      e.preventDefault()
      const p = local(e)
      zoomAt(Math.exp(-e.deltaY * 0.0015), p.x, p.y)
    }
    const onKey = (e: KeyboardEvent) => {
      const v = view.current
      const step = (10 * RAD) / Math.sqrt(v.zoom)
      if (e.key === 'ArrowLeft') v.yaw += step
      else if (e.key === 'ArrowRight') v.yaw -= step
      else if (e.key === 'ArrowUp') v.tilt = Math.min(TILT_MAX, v.tilt + step)
      else if (e.key === 'ArrowDown') v.tilt = Math.max(-TILT_MAX, v.tilt - step)
      else if (e.key === '+' || e.key === '=') return void (e.preventDefault(), zoomAt(1.4))
      else if (e.key === '-') return void (e.preventDefault(), zoomAt(1 / 1.4))
      else if (e.key === 'Escape') return void select.current(null)
      else return
      e.preventDefault()
      moving()
    }
    const onVis = () => schedule()
    tc.addEventListener('pointerdown', onDown)
    tc.addEventListener('pointermove', onMove)
    tc.addEventListener('pointerup', onUp)
    tc.addEventListener('pointercancel', onUp)
    tc.addEventListener('pointerleave', () => setTip(null))
    tc.addEventListener('wheel', onWheel, { passive: false })
    tc.addEventListener('keydown', onKey)
    document.addEventListener('visibilitychange', onVis)
    return () => {
      alive = false
      window.clearTimeout(detailTimer)
      window.clearTimeout(idleTimer)
      if (raf !== 0) cancelAnimationFrame(raf)
      ro?.disconnect()
      api.current = null
      tc.removeEventListener('pointerdown', onDown)
      tc.removeEventListener('pointermove', onMove)
      tc.removeEventListener('pointerup', onUp)
      tc.removeEventListener('pointercancel', onUp)
      tc.removeEventListener('wheel', onWheel)
      tc.removeEventListener('keydown', onKey)
      document.removeEventListener('visibilitychange', onVis)
    }
  }, [reduced])

  // Datos nuevos: se guardan para el dibujo y se vuelve a dibujar la capa de arriba.
  useEffect(() => {
    data.current = { vessels, ports, chokepoints, tracks, selected, now, presence, gaps }
    select.current = onSelect
    api.current?.redraw()
  }, [vessels, ports, chokepoints, tracks, selected, now, presence, gaps, onSelect])

  // Al elegir un buque, el globo lo pone en el centro y se acerca.
  const focused = useRef<string | null>(null)
  useEffect(() => {
    if (selected === focused.current) return
    focused.current = selected
    const v = selected ? vessels.find((x) => x.mmsi === selected) : null
    if (v) api.current?.focus(v.lon, v.lat)
  }, [selected, vessels])

  // Un paso estrecho pedido (código `ORMUZ` de la paleta, #1114): se centra una vez por pedido,
  // cuando el paso ya está en la lista. `data-center` deja ver el centro pedido (pruebas y QA).
  const gateFocused = useRef<string | null>(null)
  useEffect(() => {
    if (!focus) return
    const key = `${focus.id}#${focus.seq}`
    if (gateFocused.current === key) return
    const c = chokepoints.find((x) => x.id === focus.id)
    if (!c) return
    gateFocused.current = key
    if (api.current) api.current.focus(c.lon, c.lat, GATE_ZOOM)
    else
      view.current = {
        yaw: -c.lon * RAD,
        tilt: c.lat * RAD,
        zoom: Math.max(view.current.zoom, GATE_ZOOM),
      }
    if (wrap.current) wrap.current.dataset.center = `${c.lon},${c.lat}`
  }, [focus, chokepoints])

  const btn =
    'grid size-8 place-items-center rounded-md border border-white/15 bg-black/55 text-white/85 backdrop-blur transition-colors hover:bg-black/75 hover:text-white focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none'
  return (
    <div
      ref={wrap}
      data-ais-globe
      data-land={hd ? 'hd' : 'simple'}
      className={cn(
        'relative aspect-square w-full touch-none overflow-hidden rounded-xl select-none',
        className,
      )}
      style={{ background: `radial-gradient(circle at 50% 45%, #0d1520 0%, ${PALETTE.space} 70%)` }}
    >
      <canvas ref={landCv} aria-hidden className="absolute inset-0 size-full" />
      <canvas
        ref={topCv}
        tabIndex={0}
        role="img"
        aria-label={`${label}. Arrastrá o usá las flechas para girarlo; rueda, pellizco o las teclas + y − para acercar.`}
        className="absolute inset-0 size-full cursor-grab outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset active:cursor-grabbing"
      />
      <div className="absolute top-2 right-2 flex flex-col gap-1">
        <button
          type="button"
          className={btn}
          aria-label="Acercar"
          onClick={() => api.current?.zoomBy(1.6)}
        >
          <Plus className="size-4" aria-hidden />
        </button>
        <button
          type="button"
          className={btn}
          aria-label="Alejar"
          onClick={() => api.current?.zoomBy(1 / 1.6)}
        >
          <Minus className="size-4" aria-hidden />
        </button>
        <button
          type="button"
          className={btn}
          aria-label="Volver a la vista inicial"
          onClick={() => api.current?.reset()}
        >
          <RotateCcw className="size-4" aria-hidden />
        </button>
      </div>
      {tip && (
        <div
          role="tooltip"
          className="pointer-events-none absolute z-10 -translate-x-1/2 -translate-y-[calc(100%+12px)] rounded-md border border-white/15 bg-black/80 px-2 py-1 text-[11.5px] leading-tight whitespace-nowrap text-white shadow-lg backdrop-blur"
          style={{ left: tip.x, top: tip.y }}
        >
          <span className="block font-semibold">{tip.name}</span>
          {tip.note && <span className="block text-white/65">{tip.note}</span>}
        </div>
      )}
    </div>
  )
}

/** Rampa secuencial de un solo tono (ámbar), de transparente a casi opaco. */
function presenceColor(k: number): string {
  const t = Math.max(0, Math.min(1, k))
  return `rgba(255, ${Math.round(196 - 90 * t)}, ${Math.round(80 - 50 * t)}, ${(0.12 + 0.6 * t).toFixed(3)})`
}

function label2(ctx: CanvasRenderingContext2D, text: string, x: number, y: number, color: string) {
  ctx.font = '600 10.5px ui-sans-serif, system-ui'
  ctx.lineWidth = 3
  ctx.strokeStyle = 'rgba(8,12,18,0.85)'
  ctx.strokeText(text, x, y)
  ctx.fillStyle = color
  ctx.fillText(text, x, y)
}
