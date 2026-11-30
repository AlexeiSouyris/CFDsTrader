/**
 * Globo de rutas (#903), basado en el componente "route-globe" de 21st.dev que pegó el dueño:
 * globo de puntos en un canvas 2D, arcos desde un puerto central, cometas que recorren cada arco,
 * un pulso al llegar y arrastre con inercia. Reescrito para el proyecto: colores de los tokens del
 * tema, textos en español, `prefers-reduced-motion` (sin cometas ni giro solo) y sin dependencias.
 * Solo dibuja lo que recibe: no calcula nada de trading.
 */
import { useEffect, useRef, useState, useSyncExternalStore, type CSSProperties } from 'react'

import { cn } from '@/lib/utils'

import {
  angle,
  drawGlobe,
  landDots,
  project,
  slerp,
  toVec,
  type Vec3,
  type View,
} from './route-globe-utils/globe'

export type Place = { name: string; lon: number; lat: number; note?: string }
export type GlobeTheme = {
  ground: string
  land: string
  arc: string
  glow: string
  text: string
  muted: string
  /** Pasos estrechos y puntos calientes. */
  hot: string
  /** Buques (posiciones reales que manda el motor). */
  vessel: string
}

type Props = {
  hub: Place
  places: readonly Place[]
  /** Puntos calientes fijos (por ejemplo, pasos estrechos), dibujados como rombos. */
  hotspots?: readonly Place[]
  /** Posiciones de buques (puntos chicos). La UI no las calcula: las dibuja tal cual. */
  vessels?: readonly Place[]
  /** Nombre accesible del globo. */
  label: string
  theme?: GlobeTheme
  motion?: 'full' | 'reduced'
  className?: string
  style?: CSSProperties
}

const RAD = Math.PI / 180
const TILT = 18 * RAD
const TILT_MAX = 0.9
const CYCLE = 3.6
const SEGMENTS = 48
const TAIL = 10
const IDLE = 2.5
const SPIN = 0.08

/** Colores por defecto: variables del tema (claro y oscuro) vía `--rg-*`. */
const TOKENS =
  '[--rg-ground:var(--surface)] [--rg-land:var(--muted-foreground)] [--rg-arc:var(--info)] [--rg-glow:var(--primary)] [--rg-text:var(--foreground)] [--rg-muted:var(--muted-foreground)] [--rg-hot:var(--chart-down)] [--rg-vessel:var(--chart-up)]'

function readTheme(el: HTMLElement): GlobeTheme {
  const s = getComputedStyle(el)
  const v = (k: string, d: string) => s.getPropertyValue(k).trim() || d
  return {
    ground: v('--rg-ground', '#121417'),
    land: v('--rg-land', '#959ba3'),
    arc: v('--rg-arc', '#4fc3dc'),
    glow: v('--rg-glow', '#f0b429'),
    text: v('--rg-text', '#e4e6e9'),
    muted: v('--rg-muted', '#959ba3'),
    hot: v('--rg-hot', '#e0686a'),
    vessel: v('--rg-vessel', '#3fbf8c'),
  }
}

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

const NONE: readonly Place[] = []

type Route = { place: Place; pts: Vec3[] }

/** Arco elevado por círculo máximo: más alto cuanto más lejos queda el destino. */
function buildRoute(hub: Vec3, place: Place): Route {
  const d = toVec(place.lon, place.lat)
  const h = 0.06 + angle(hub, d) * 0.12
  const pts: Vec3[] = []
  for (let i = 0; i <= SEGMENTS; i++) {
    const u = i / SEGMENTS
    const p = slerp(hub, d, u)
    const k = 1 + h * Math.sin(Math.PI * u)
    pts.push([p[0] * k, p[1] * k, p[2] * k])
  }
  return { place, pts }
}

/** Visible si está del lado de la vista o, elevado, fuera de la silueta del globo. */
function seen(p: { x: number; y: number; z: number }, view: View): boolean {
  if (p.z > 0) return true
  const dx = (p.x - view.cx) / view.r
  const dy = (p.y - view.cy) / view.r
  return dx * dx + dy * dy > 1
}

export function RouteGlobe({
  hub,
  places,
  hotspots = NONE,
  vessels = NONE,
  label,
  theme,
  motion,
  className,
  style,
}: Props) {
  const wrap = useRef<HTMLDivElement>(null)
  const canvas = useRef<HTMLCanvasElement>(null)
  const [tip, setTip] = useState<{ x: number; y: number; place: Place } | null>(null)
  const systemReduced = useSyncExternalStore(subscribeReduced, prefersReduced, () => false)
  const reduced = motion === undefined ? systemReduced : motion === 'reduced'

  useEffect(() => {
    const el = wrap.current
    const cv = canvas.current
    if (!el || !cv) return
    const ctx = cv.getContext('2d')
    if (!ctx) return

    const H = toVec(hub.lon, hub.lat)
    const routes = places.map((p) => buildRoute(H, p))
    const hotVecs = hotspots.map((place) => ({ place, v: toVec(place.lon, place.lat) }))
    const shipVecs = vessels.map((place) => ({ place, v: toVec(place.lon, place.lat) }))
    let colors = theme ?? readTheme(el)
    let dots: Vec3[] = []
    let w = 0
    let yaw = -hub.lon * RAD
    let tilt = TILT
    let vy = 0
    let vt = 0
    let idle = IDLE
    let drag: { x: number; y: number; t: number } | null = null
    let raf = 0
    let last = 0
    let clock = 0
    let visible = true
    let sinceTheme = 0

    const view = (): View => ({ cx: w / 2, cy: w / 2, r: w * 0.42, yaw, tilt })

    const draw = () => {
      const v = view()
      ctx.clearRect(0, 0, w, w)
      drawGlobe(ctx, dots, v, colors)
      const n = routes.length
      routes.forEach((route, i) => {
        const pr = route.pts.map((p) => project(p, v))
        ctx.lineWidth = 1.2
        ctx.strokeStyle = colors.arc
        for (let s = 0; s < SEGMENTS; s++) {
          const a = pr[s]
          const b = pr[s + 1]
          ctx.globalAlpha = seen(a, v) && seen(b, v) ? 0.38 : 0.06
          ctx.beginPath()
          ctx.moveTo(a.x, a.y)
          ctx.lineTo(b.x, b.y)
          ctx.stroke()
        }
        const end = pr[SEGMENTS]
        const endSeen = end.z > 0
        if (!reduced) {
          const ph = (clock / CYCLE + i / n) % 1
          if (ph < 0.7) {
            const head = (ph / 0.7) * SEGMENTS
            for (let k = 0; k < TAIL; k++) {
              const s = Math.floor(head) - k
              if (s < 0) break
              const p = pr[s]
              if (!seen(p, v)) continue
              ctx.globalAlpha = (1 - k / TAIL) * 0.95
              ctx.fillStyle = colors.glow
              ctx.beginPath()
              ctx.arc(p.x, p.y, 2.2 - k * 0.15, 0, Math.PI * 2)
              ctx.fill()
            }
          } else if (endSeen) {
            const q = (ph - 0.7) / 0.3
            ctx.globalAlpha = 1 - q
            ctx.strokeStyle = colors.glow
            ctx.beginPath()
            ctx.arc(end.x, end.y, 3 + q * 12, 0, Math.PI * 2)
            ctx.stroke()
          }
        }
        if (endSeen) {
          ctx.globalAlpha = 1
          ctx.fillStyle = colors.arc
          ctx.beginPath()
          ctx.arc(end.x, end.y, 2.6, 0, Math.PI * 2)
          ctx.fill()
        }
      })
      ctx.lineWidth = 1.4
      for (const hs of hotVecs) {
        const p = project(hs.v, v)
        if (p.z <= 0) continue
        const s = 5
        ctx.globalAlpha = 0.25 + 0.75 * p.z
        ctx.strokeStyle = colors.hot
        ctx.fillStyle = colors.hot
        ctx.beginPath()
        ctx.moveTo(p.x, p.y - s)
        ctx.lineTo(p.x + s, p.y)
        ctx.lineTo(p.x, p.y + s)
        ctx.lineTo(p.x - s, p.y)
        ctx.closePath()
        ctx.stroke()
        ctx.beginPath()
        ctx.arc(p.x, p.y, 1.4, 0, Math.PI * 2)
        ctx.fill()
      }
      ctx.fillStyle = colors.vessel
      for (const sh of shipVecs) {
        const p = project(sh.v, v)
        if (p.z <= 0) continue
        ctx.globalAlpha = 0.35 + 0.65 * p.z
        ctx.beginPath()
        ctx.arc(p.x, p.y, 1.8, 0, Math.PI * 2)
        ctx.fill()
      }
      const hp = project(H, v)
      if (hp.z > 0) {
        ctx.globalAlpha = 1
        ctx.fillStyle = colors.glow
        ctx.beginPath()
        ctx.arc(hp.x, hp.y, 3.6, 0, Math.PI * 2)
        ctx.fill()
        const q = reduced ? 0.4 : (clock % 2) / 2
        ctx.globalAlpha = reduced ? 0.6 : 1 - q
        ctx.strokeStyle = colors.glow
        ctx.beginPath()
        ctx.arc(hp.x, hp.y, 5 + q * 14, 0, Math.PI * 2)
        ctx.stroke()
      }
      ctx.globalAlpha = 1
    }

    const frame = (now: number) => {
      raf = 0
      const dt = last === 0 ? 0 : Math.min(0.05, (now - last) / 1000)
      last = now
      clock += dt
      sinceTheme += dt
      if (!theme && sinceTheme > 1) {
        colors = readTheme(el)
        sinceTheme = 0
      }
      if (!drag) {
        idle += dt
        yaw += vy * dt
        tilt = Math.max(-TILT_MAX, Math.min(TILT_MAX, tilt + vt * dt))
        const decay = Math.pow(0.05, dt)
        vy *= decay
        vt *= decay
        if (idle > IDLE) yaw += SPIN * dt
      }
      draw()
      schedule()
    }

    const schedule = () => {
      if (reduced || !visible || document.hidden || raf !== 0) return
      raf = requestAnimationFrame(frame)
    }

    const resize = () => {
      const width = Math.round(el.clientWidth)
      if (width === 0) return
      const dpr = Math.min(2, window.devicePixelRatio || 1)
      w = width
      cv.width = Math.round(width * dpr)
      cv.height = Math.round(width * dpr)
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
      dots = landDots(width < 480 ? 18000 : 30000)
      draw()
    }

    const ro = new ResizeObserver(resize)
    ro.observe(el)
    resize()

    let io: IntersectionObserver | null = null
    if (typeof IntersectionObserver !== 'undefined') {
      io = new IntersectionObserver(([e]) => {
        visible = e?.isIntersecting ?? true
        if (visible) {
          last = 0
          schedule()
        }
      })
      io.observe(el)
    }
    const onVis = () => {
      last = 0
      schedule()
    }
    document.addEventListener('visibilitychange', onVis)
    const mo = new MutationObserver(() => {
      if (theme) return
      colors = readTheme(el)
      draw()
    })
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] })

    const local = (e: PointerEvent) => {
      const r = cv.getBoundingClientRect()
      return { x: e.clientX - r.left, y: e.clientY - r.top }
    }
    const onDown = (e: PointerEvent) => {
      const p = local(e)
      drag = { ...p, t: performance.now() }
      vy = 0
      vt = 0
      idle = 0
      cv.setPointerCapture?.(e.pointerId)
      setTip(null)
    }
    const onMove = (e: PointerEvent) => {
      const p = local(e)
      if (drag) {
        const v = view()
        const now = performance.now()
        const dts = Math.max(0.001, (now - drag.t) / 1000)
        const dy = (p.x - drag.x) / v.r
        const dtl = (p.y - drag.y) / v.r
        yaw += dy
        tilt = Math.max(-TILT_MAX, Math.min(TILT_MAX, tilt + dtl))
        vy = dy / dts
        vt = dtl / dts
        drag = { ...p, t: now }
        if (reduced) draw()
        return
      }
      const v = view()
      let best: { d: number; place: Place; x: number; y: number } | null = null
      for (const r of routes) {
        const end = project(r.pts[SEGMENTS], v)
        if (end.z <= 0) continue
        const d = Math.hypot(end.x - p.x, end.y - p.y)
        if (d < 18 && (!best || d < best.d)) best = { d, place: r.place, x: end.x, y: end.y }
      }
      for (const hs of [...hotVecs, ...shipVecs]) {
        const q = project(hs.v, v)
        if (q.z <= 0) continue
        const d = Math.hypot(q.x - p.x, q.y - p.y)
        if (d < 18 && (!best || d < best.d)) best = { d, place: hs.place, x: q.x, y: q.y }
      }
      setTip(best ? { x: best.x, y: best.y, place: best.place } : null)
    }
    const onUp = (e: PointerEvent) => {
      drag = null
      idle = 0
      cv.releasePointerCapture?.(e.pointerId)
      if (reduced) {
        vy = 0
        vt = 0
      }
      last = 0
      schedule()
    }
    const onLeave = () => setTip(null)
    const onKey = (e: KeyboardEvent) => {
      const step = 10 * RAD
      if (e.key === 'ArrowLeft') yaw += step
      else if (e.key === 'ArrowRight') yaw -= step
      else if (e.key === 'ArrowUp') tilt = Math.min(TILT_MAX, tilt + step)
      else if (e.key === 'ArrowDown') tilt = Math.max(-TILT_MAX, tilt - step)
      else return
      e.preventDefault()
      idle = 0
      draw()
    }
    cv.addEventListener('pointerdown', onDown)
    cv.addEventListener('pointermove', onMove)
    cv.addEventListener('pointerup', onUp)
    cv.addEventListener('pointercancel', onUp)
    cv.addEventListener('pointerleave', onLeave)
    cv.addEventListener('keydown', onKey)
    schedule()

    return () => {
      if (raf !== 0) cancelAnimationFrame(raf)
      ro.disconnect()
      io?.disconnect()
      mo.disconnect()
      document.removeEventListener('visibilitychange', onVis)
      cv.removeEventListener('pointerdown', onDown)
      cv.removeEventListener('pointermove', onMove)
      cv.removeEventListener('pointerup', onUp)
      cv.removeEventListener('pointercancel', onUp)
      cv.removeEventListener('pointerleave', onLeave)
      cv.removeEventListener('keydown', onKey)
    }
  }, [hub, places, hotspots, vessels, theme, reduced])

  return (
    <div
      ref={wrap}
      data-route-globe
      data-motion={reduced ? 'reduced' : 'full'}
      className={cn('rg relative aspect-square w-full touch-none select-none', TOKENS, className)}
      style={style}
    >
      <canvas
        ref={canvas}
        tabIndex={0}
        role="img"
        aria-label={`${label}. Arrastrá o usá las flechas para girarlo.`}
        className="rg__canvas absolute inset-0 size-full cursor-grab rounded-full outline-none focus-visible:ring-2 focus-visible:ring-ring active:cursor-grabbing"
      />
      {tip && (
        <div
          role="tooltip"
          className="rg__tip pointer-events-none absolute z-10 -translate-x-1/2 -translate-y-[calc(100%+10px)] rounded-md border border-border bg-card px-2 py-1 text-[11.5px] leading-tight whitespace-nowrap text-[var(--rg-text)] shadow-md"
          style={{ left: tip.x, top: tip.y }}
        >
          <span className="block font-semibold">{tip.place.name}</span>
          {tip.place.note && <span className="block text-[var(--rg-muted)]">{tip.place.note}</span>}
        </div>
      )}
      <ul className="rg__sr sr-only" aria-label={`Rutas desde ${hub.name}`}>
        {places.map((p) => (
          <li key={`${p.name}-${p.lon}-${p.lat}`}>
            {hub.name} → {p.name}
            {p.note ? `: ${p.note}` : ''}
          </li>
        ))}
      </ul>
      {hotspots.length > 0 && (
        <ul className="rg__sr sr-only" aria-label="Puntos calientes marcados">
          {hotspots.map((p) => (
            <li key={`${p.name}-${p.lon}-${p.lat}`}>
              {p.name}
              {p.note ? `: ${p.note}` : ''}
            </li>
          ))}
        </ul>
      )}
      {vessels.length > 0 && (
        <p className="rg__sr sr-only">
          {vessels.length === 1
            ? '1 buque tanque marcado en el globo.'
            : `${vessels.length} buques tanque marcados en el globo.`}
        </p>
      )}
    </div>
  )
}
