/**
 * Globo AIS de Energía (#1035): tierra en matriz de píxeles nítida (Natural Earth 1:50m), océano
 * oscuro, zoom (rueda, pellizco, botones y teclas + y −), giro con arrastre o flechas. Buques con
 * modelos low-poly por categoría orientados por la proa (o el rumbo sobre el fondo), puertos y
 * pasos estrechos como marcadores 3D (el color del paso es su estado según el AIS). Clic en un
 * buque: lo elige. Rutas: lo pasado continuo, lo estimado punteado. Solo dibuja lo que manda el
 * motor.
 */
import { Minus, Plus, RotateCcw } from 'lucide-react'
import { useEffect, useRef, useState, useSyncExternalStore } from 'react'

import type { AisPort, AisVessel, ChokepointState, GatewayAisTrack } from '@/lib/ais-contracts'
import { cn } from '@/lib/utils'

import { coarseMask, loadLandMask, type LandMask } from './land-mask'
import {
  CATEGORY_STYLE,
  GATE_MODEL,
  PORT_COLOR,
  PORT_MODEL,
  STATE_STYLE,
  UNCLASSIFIED,
  shipModel,
  vesselColor,
  vesselHeading,
} from './models'
import { PALETTE, drawLand, drawMarker, drawMesh, drawPath, projectV, type View } from './render'
import { toVec } from '../route-globe-utils/globe'

export type GlobeChokepoint = {
  id: string
  name: string
  lat: number
  lon: number
  state: ChokepointState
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
  label: string
  motion?: 'full' | 'reduced'
  className?: string
}

const RAD = Math.PI / 180
const ZOOM_MIN = 1
const ZOOM_MAX = 48
const TILT_MAX = 1.25
const PITCH = 2.5
const START = { lon: 54, lat: 22 }

function prefersReduced(): boolean {
  return (
    typeof window !== 'undefined' &&
    window.matchMedia?.('(prefers-reduced-motion: reduce)').matches === true
  )
}
function subscribeReduced(on: () => void): () => void {
  const mq = window.matchMedia?.('(prefers-reduced-motion: reduce)')
  mq?.addEventListener?.('change', on)
  return () => mq?.removeEventListener?.('change', on)
}

type Hit = {
  kind: 'ship' | 'port' | 'gate'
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
  label,
  motion,
  className,
}: Props) {
  const wrap = useRef<HTMLDivElement>(null)
  const landCv = useRef<HTMLCanvasElement>(null)
  const topCv = useRef<HTMLCanvasElement>(null)
  const systemReduced = useSyncExternalStore(subscribeReduced, prefersReduced, () => false)
  const reduced = motion === undefined ? systemReduced : motion === 'reduced'
  const [tip, setTip] = useState<Hit | null>(null)
  const [hd, setHd] = useState(false)
  const view = useRef({ yaw: -START.lon * RAD, tilt: START.lat * RAD, zoom: 1.25 })
  const api = useRef<{
    redraw: () => void
    zoomBy: (k: number) => void
    reset: () => void
    focus: (lon: number, lat: number) => void
  }>(null)
  const data = useRef({ vessels, ports, chokepoints, tracks, selected, now })
  const select = useRef(onSelect)

  useEffect(() => {
    const el = wrap.current
    const lc = landCv.current
    const tc = topCv.current
    if (!el || !lc || !tc) return
    const lctx = lc.getContext('2d')
    const ctx = tc.getContext('2d')
    if (!lctx || !ctx) return
    let mask: LandMask = coarseMask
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
      mask = m
      setHd(m.hd)
      landDirty = true
      schedule()
    })

    const geom = (): View => {
      const v = view.current
      return { cx: w / 2, cy: h / 2, r: Math.min(w, h) * 0.46 * v.zoom, yaw: v.yaw, tilt: v.tilt }
    }

    const drawLandLayer = () => {
      const g = geom()
      const img = lctx.createImageData(lc.width, lc.height)
      drawLand(img, g, dpr, mask, PITCH)
      lctx.putImageData(img, 0, 0)
      landDirty = false
    }

    const drawTop = () => {
      const g = geom()
      const d = data.current
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
      ctx.clearRect(0, 0, w, h)
      // Halo del borde.
      if (g.r < Math.hypot(w, h)) {
        const grad = ctx.createRadialGradient(g.cx, g.cy, g.r * 0.98, g.cx, g.cy, g.r * 1.06)
        grad.addColorStop(0, 'rgba(90,170,255,0.28)')
        grad.addColorStop(1, 'rgba(90,170,255,0)')
        ctx.fillStyle = grad
        ctx.beginPath()
        ctx.arc(g.cx, g.cy, g.r * 1.06, 0, Math.PI * 2)
        ctx.fill()
      }
      const z = view.current.zoom
      hits = []
      // Rutas: lo guardado continuo, lo estimado punteado.
      for (const [mmsi, t] of d.tracks) {
        const v = d.vessels.find((x) => x.mmsi === mmsi)
        const color = v ? vesselColor(v) : UNCLASSIFIED.color
        const sel = mmsi === d.selected
        const past = t.past.map((p) => [p.lat, p.lon] as const)
        drawPath(ctx, past, g, { color, width: sel ? 2.2 : 1.2, alpha: sel ? 0.95 : 0.55 })
        if (t.predicted) {
          const mid = drawPath(ctx, t.predicted.points, g, {
            color: '#e9eef5',
            width: sel ? 1.6 : 1,
            dash: [5, 5],
            alpha: sel ? 0.9 : 0.45,
          })
          if (sel && mid) {
            ctx.font = '600 10.5px ui-sans-serif, system-ui'
            const text = 'ruta estimada'
            const tw = ctx.measureText(text).width
            ctx.fillStyle = 'rgba(4,7,12,0.82)'
            ctx.fillRect(mid.x + 6, mid.y - 9, tw + 8, 15)
            ctx.fillStyle = '#e9eef5'
            ctx.fillText(text, mid.x + 10, mid.y + 2)
          }
        }
      }
      // Puertos.
      const portSize = Math.min(20, 5 + 3 * Math.log2(z + 1))
      for (const p of d.ports) {
        const color = PORT_COLOR[p.kinds[0]] ?? '#ffffff'
        if (
          drawMesh(
            ctx,
            PORT_MODEL,
            { lon: p.lon, lat: p.lat, heading: 0, size: portSize, color, zScale: 1 },
            g,
          )
        ) {
          const s = projectV(toVec(p.lon, p.lat), g)
          hits.push({
            kind: 'port',
            id: p.id,
            x: s.x,
            y: s.y,
            name: p.name,
            note: `puerto · ${p.kinds.join(', ')}`,
          })
          if (z >= 5) label2(ctx, p.name, s.x + 7, s.y + 3, '#cdd6e2')
        }
      }
      // Pasos estrechos: compuerta del color de su estado; pulso si no es normal.
      const gateSize = Math.min(26, 8 + 4 * Math.log2(z + 1))
      for (const c of d.chokepoints) {
        const color = STATE_STYLE[c.state].color
        const s = projectV(toVec(c.lon, c.lat), g)
        if (s.z <= 0.02) continue
        if (c.state === 'reducido' || c.state === 'casi_cerrado') {
          const q = reduced ? 0.5 : (clock % 1.6) / 1.6
          ctx.globalAlpha = reduced ? 0.6 : 1 - q
          ctx.strokeStyle = color
          ctx.lineWidth = 1.5
          ctx.beginPath()
          ctx.arc(s.x, s.y, gateSize * (0.6 + q), 0, Math.PI * 2)
          ctx.stroke()
          ctx.globalAlpha = 1
        }
        drawMesh(
          ctx,
          GATE_MODEL,
          { lon: c.lon, lat: c.lat, heading: 90, size: gateSize, color, zScale: 1 },
          g,
        )
        hits.push({
          kind: 'gate',
          id: c.id,
          x: s.x,
          y: s.y,
          name: c.name,
          note: `según AIS: ${STATE_STYLE[c.state].label}`,
        })
        label2(ctx, c.name, s.x + gateSize * 0.6, s.y - gateSize * 0.5, '#f2f5f9')
      }
      // Buques, de atrás hacia adelante.
      const size = Math.min(64, 7.5 * Math.sqrt(z))
      const list = d.vessels
        .map((v) => ({ v, s: projectV(toVec(v.lon, v.lat), g) }))
        .filter((x) => x.s.z > 0.02)
        .sort((a, b) => a.s.z - b.s.z)
      const detailed = size >= 12 && list.length <= 900
      for (const { v, s } of list) {
        const age = (d.now - Date.parse(v.available_at)) / 60_000
        const alpha = age > 30 ? 0.5 : 1
        const lenK = v.length_m ? Math.max(0.75, Math.min(1.35, Math.sqrt(v.length_m / 250))) : 1
        const heading = vesselHeading(v)
        const draw = {
          lon: v.lon,
          lat: v.lat,
          heading,
          size: size * lenK,
          color: vesselColor(v),
          alpha,
          zScale: 1.6,
        }
        if (detailed && heading !== null) drawMesh(ctx, shipModel(v.category), draw, g)
        else drawMarker(ctx, draw, g)
        hits.push({
          kind: 'ship',
          id: v.mmsi,
          x: s.x,
          y: s.y,
          name: v.name ?? `MMSI ${v.mmsi}`,
          note: v.category ? CATEGORY_STYLE[v.category].label : UNCLASSIFIED.label,
        })
        if (v.mmsi === d.selected) {
          const q = reduced ? 0.4 : (clock % 1.2) / 1.2
          ctx.strokeStyle = '#ffffff'
          ctx.globalAlpha = reduced ? 0.9 : 1 - q * 0.7
          ctx.lineWidth = 1.5
          ctx.beginPath()
          ctx.arc(s.x, s.y, size * 0.7 + q * 8, 0, Math.PI * 2)
          ctx.stroke()
          ctx.globalAlpha = 1
          label2(ctx, v.name ?? v.mmsi, s.x + size * 0.7 + 6, s.y - 4, '#ffffff')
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
      redraw(true)
    }
    api.current = {
      redraw: () => redraw(false),
      zoomBy: (k) => zoomAt(k),
      reset: () => {
        view.current = { yaw: -START.lon * RAD, tilt: START.lat * RAD, zoom: 1.25 }
        redraw(true)
      },
      focus: (lon, lat) => {
        const v = view.current
        view.current = { yaw: -lon * RAD, tilt: lat * RAD, zoom: Math.max(v.zoom, 8) }
        redraw(true)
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
        redraw(true)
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
      redraw(true)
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
    data.current = { vessels, ports, chokepoints, tracks, selected, now }
    select.current = onSelect
    api.current?.redraw()
  }, [vessels, ports, chokepoints, tracks, selected, now, onSelect])

  // Al elegir un buque, el globo lo pone en el centro y se acerca.
  const focused = useRef<string | null>(null)
  useEffect(() => {
    if (selected === focused.current) return
    focused.current = selected
    const v = selected ? vessels.find((x) => x.mmsi === selected) : null
    if (v) api.current?.focus(v.lon, v.lat)
  }, [selected, vessels])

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
      style={{ background: `radial-gradient(circle at 50% 45%, #0b1628 0%, ${PALETTE.space} 70%)` }}
    >
      <canvas
        ref={landCv}
        aria-hidden
        className="absolute inset-0 size-full [image-rendering:pixelated]"
      />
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

function label2(ctx: CanvasRenderingContext2D, text: string, x: number, y: number, color: string) {
  ctx.font = '600 10.5px ui-sans-serif, system-ui'
  ctx.lineWidth = 3
  ctx.strokeStyle = 'rgba(4,7,12,0.85)'
  ctx.strokeText(text, x, y)
  ctx.fillStyle = color
  ctx.fillText(text, x, y)
}
