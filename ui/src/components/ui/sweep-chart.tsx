/**
 * El gráfico del barrido de variantes (#1028): una curva de capital por corrida (mercado ×
 * variante), finas, del color del mercado, con la opacidad según el puesto que manda el motor al
 * terminar. Los ejes muestran todo el período desde el principio (vista alejada) y la escala de
 * capital se ajusta sola con margen a medida que llegan curvas. Sin animaciones: cada curva
 * aparece cuando el motor la termina de calcular.
 *
 * Dos lienzos: abajo todas las curvas (se redibuja solo cuando llegan datos), arriba la curva
 * bajo el mouse y la elegida (se redibuja al mover el mouse). Solo dibuja lo que llega; ubicar
 * puntos en pantalla y buscar la curva más cercana al puntero es presentación, no trading.
 */
import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react'

import { MONEY, MONTH, monthTicks, niceTicks, rankAlpha } from '@/lib/sweep-scale'
import { useElementWidth } from '@/lib/use-element-width'

export type SweepLine = {
  key: string
  market: string
  /** `at` en ms UTC y capital como número, solo para ubicar en pantalla. */
  points: { t: number; y: number }[]
  base: boolean
  /** Puesto del motor (1 = mejor), si ya terminó. */
  rank?: number
}

const PAD = { left: 64, right: 14, top: 12, bottom: 26 }

type Scale = {
  x: (t: number) => number
  y: (v: number) => number
  t: (x: number) => number
}

function css(el: Element, name: string, fallback: string) {
  return getComputedStyle(el).getPropertyValue(name).trim() || fallback
}

function setup(canvas: HTMLCanvasElement, w: number, h: number) {
  const dpr = window.devicePixelRatio || 1
  canvas.width = Math.round(w * dpr)
  canvas.height = Math.round(h * dpr)
  const ctx = canvas.getContext('2d')
  ctx?.setTransform(dpr, 0, 0, dpr, 0, 0)
  ctx?.clearRect(0, 0, w, h)
  return ctx
}

/** El valor de la curva en `t` (interpolado entre los dos puntos vecinos), o null afuera. */
function valueAt(points: SweepLine['points'], t: number): number | null {
  if (points.length === 0 || t < points[0].t || t > points[points.length - 1].t) return null
  let lo = 0
  let hi = points.length - 1
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1
    if (points[mid].t <= t) lo = mid
    else hi = mid
  }
  const a = points[lo]
  const b = points[hi]
  return b.t === a.t ? a.y : a.y + ((b.y - a.y) * (t - a.t)) / (b.t - a.t)
}

export function SweepChart({
  lines,
  domain,
  baseline,
  colors,
  log,
  selected,
  height = 380,
  onSelect,
  tooltip,
  label,
}: {
  lines: SweepLine[]
  /** Todo el período: del primer `from` al último `to` de los mercados. */
  domain: [number, number] | null
  /** Capital inicial (línea de referencia). */
  baseline: number | null
  colors: Record<string, string>
  log: boolean
  selected: string | null
  height?: number
  onSelect: (key: string) => void
  tooltip: (key: string) => ReactNode
  label: string
}) {
  const [box, width] = useElementWidth<HTMLDivElement>(720, 280)
  const base = useRef<HTMLCanvasElement>(null)
  const over = useRef<HTMLCanvasElement>(null)
  const [hover, setHover] = useState<{ key: string; x: number; y: number } | null>(null)

  const scale = useMemo<Scale | null>(() => {
    if (!domain) return null
    let lo = baseline ?? Infinity
    let hi = baseline ?? -Infinity
    for (const l of lines)
      for (const p of l.points) {
        if (p.y < lo) lo = p.y
        if (p.y > hi) hi = p.y
      }
    if (!Number.isFinite(lo) || !Number.isFinite(hi)) return null
    const f = (v: number) => (log ? Math.log10(Math.max(v, 1e-9)) : v)
    let [a, b] = [f(lo), f(hi)]
    if (b - a < 1e-9) [a, b] = [a - 1, b + 1]
    const head = (b - a) * 0.08
    ;[a, b] = [a - head, b + head]
    const [t0, t1] = domain
    const iw = width - PAD.left - PAD.right
    const ih = height - PAD.top - PAD.bottom
    return {
      x: (t) => PAD.left + ((t - t0) / (t1 - t0 || 1)) * iw,
      y: (v) => PAD.top + (1 - (f(v) - a) / (b - a)) * ih,
      t: (x) => t0 + ((x - PAD.left) / iw) * (t1 - t0),
    }
  }, [lines, domain, baseline, log, width, height])

  // capa de abajo: ejes y todas las curvas
  useEffect(() => {
    const c = base.current
    if (!c) return
    const ctx = setup(c, width, height)
    if (!ctx || !scale || !domain) return
    const grid = css(c, '--chart-grid', 'rgba(128,128,128,0.15)')
    const muted = css(c, '--muted-foreground', '#888')
    ctx.font = '10.5px ui-sans-serif, system-ui, sans-serif'
    ctx.fillStyle = muted
    ctx.strokeStyle = grid
    ctx.lineWidth = 1
    // escala de capital
    const ys: number[] = []
    for (const l of lines) for (const p of l.points) ys.push(p.y)
    if (baseline !== null) ys.push(baseline)
    const [lo, hi] = [Math.min(...ys), Math.max(...ys)]
    const ticks = log
      ? niceTicks(lo, hi, 4).filter((v) => v > 0)
      : niceTicks(lo - (hi - lo) * 0.08, hi + (hi - lo) * 0.08, 5)
    ctx.textAlign = 'right'
    ctx.textBaseline = 'middle'
    for (const v of ticks) {
      const y = Math.round(scale.y(v)) + 0.5
      if (y < PAD.top || y > height - PAD.bottom) continue
      ctx.beginPath()
      ctx.moveTo(PAD.left, y)
      ctx.lineTo(width - PAD.right, y)
      ctx.stroke()
      ctx.fillText(MONEY.format(v), PAD.left - 8, y)
    }
    ctx.textAlign = 'center'
    ctx.textBaseline = 'top'
    for (const t of monthTicks(domain[0], domain[1], Math.max(3, Math.floor(width / 110)))) {
      const x = Math.round(scale.x(t)) + 0.5
      ctx.beginPath()
      ctx.moveTo(x, PAD.top)
      ctx.lineTo(x, height - PAD.bottom)
      ctx.stroke()
      ctx.fillText(MONTH.format(t), x, height - PAD.bottom + 7)
    }
    if (baseline !== null) {
      ctx.setLineDash([3, 4])
      ctx.strokeStyle = css(c, '--rule', grid)
      const y = Math.round(scale.y(baseline)) + 0.5
      ctx.beginPath()
      ctx.moveTo(PAD.left, y)
      ctx.lineTo(width - PAD.right, y)
      ctx.stroke()
      ctx.setLineDash([])
    }
    // las curvas: la mejor arriba
    const n = lines.length
    const sorted = [...lines].sort((a, b) => (b.rank ?? n) - (a.rank ?? n))
    ctx.save()
    ctx.beginPath()
    ctx.rect(PAD.left, PAD.top, width - PAD.left - PAD.right, height - PAD.top - PAD.bottom)
    ctx.clip()
    ctx.lineJoin = 'round'
    for (const l of sorted) {
      if (l.points.length < 2) continue
      ctx.globalAlpha = rankAlpha(l.rank, n)
      ctx.strokeStyle = colors[l.market] ?? muted
      ctx.lineWidth = l.base ? 1.6 : 1
      ctx.beginPath()
      l.points.forEach((p, i) => {
        const [x, y] = [scale.x(p.t), scale.y(p.y)]
        if (i === 0) ctx.moveTo(x, y)
        else ctx.lineTo(x, y)
      })
      ctx.stroke()
    }
    ctx.restore()
  }, [lines, scale, domain, baseline, colors, log, width, height])

  // capa de arriba: la curva bajo el mouse y la elegida
  useEffect(() => {
    const c = over.current
    if (!c) return
    const ctx = setup(c, width, height)
    if (!ctx || !scale) return
    for (const key of [selected, hover?.key]) {
      const l = key ? lines.find((x) => x.key === key) : undefined
      if (!l || l.points.length < 2) continue
      ctx.strokeStyle = colors[l.market] ?? '#888'
      ctx.lineWidth = 2.4
      ctx.beginPath()
      l.points.forEach((p, i) => {
        const [x, y] = [scale.x(p.t), scale.y(p.y)]
        if (i === 0) ctx.moveTo(x, y)
        else ctx.lineTo(x, y)
      })
      ctx.stroke()
      const last = l.points[l.points.length - 1]
      ctx.fillStyle = ctx.strokeStyle
      ctx.beginPath()
      ctx.arc(scale.x(last.t), scale.y(last.y), 3, 0, Math.PI * 2)
      ctx.fill()
    }
    if (hover) {
      ctx.strokeStyle = css(c, '--rule', 'rgba(128,128,128,0.4)')
      ctx.lineWidth = 1
      ctx.beginPath()
      ctx.moveTo(Math.round(hover.x) + 0.5, PAD.top)
      ctx.lineTo(Math.round(hover.x) + 0.5, height - PAD.bottom)
      ctx.stroke()
    }
  }, [hover, selected, lines, scale, colors, width, height])

  const nearest = (x: number, y: number): string | null => {
    if (!scale) return null
    const t = scale.t(x)
    let best: string | null = null
    let dist = 10
    for (const l of lines) {
      const v = valueAt(l.points, t)
      if (v === null) continue
      const d = Math.abs(scale.y(v) - y)
      if (d < dist) [best, dist] = [l.key, d]
    }
    return best
  }

  const at = (e: React.PointerEvent | React.MouseEvent) => {
    const r = e.currentTarget.getBoundingClientRect()
    return [e.clientX - r.left, e.clientY - r.top] as const
  }

  return (
    <div ref={box} className="relative w-full" style={{ height }}>
      <canvas
        ref={base}
        role="img"
        aria-label={label}
        className="absolute inset-0"
        style={{ width, height }}
      />
      <canvas
        ref={over}
        aria-hidden
        data-testid="sweep-overlay"
        className="absolute inset-0 cursor-crosshair"
        style={{ width, height }}
        onPointerMove={(e) => {
          const [x, y] = at(e)
          const key = nearest(x, y)
          setHover(key ? { key, x, y } : null)
        }}
        onPointerLeave={() => setHover(null)}
        onClick={(e) => {
          const [x, y] = at(e)
          const key = nearest(x, y)
          if (key) onSelect(key)
        }}
      />
      {hover && (
        <div
          role="tooltip"
          className="pointer-events-none absolute z-10 max-w-[280px] rounded-sm border border-border bg-card px-2.5 py-2 text-[11.5px] shadow-lg"
          style={{
            left: Math.min(hover.x + 14, Math.max(0, width - 290)),
            top: Math.max(0, hover.y - 10),
          }}
        >
          {tooltip(hover.key)}
        </div>
      )}
    </div>
  )
}
