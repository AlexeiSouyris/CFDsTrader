/**
 * Fondo de la app (#1027): una grilla de puntos que se desliza muy lento y unas siluetas de velas
 * tenues que pasan de derecha a izquierda, dibujadas en un canvas 2D. **Solo decoración:** las
 * velas son una caminata al azar, no son precios ni datos de ningún mercado, y la UI no calcula
 * nada con ellas. Sin vidrio ni desenfoque (#708): los paneles siguen siendo superficies lisas.
 *
 * - Opacidad baja y un desvanecido hacia el centro: los datos siguen siendo lo importante.
 * - Barato: unos 24 cuadros por segundo, densidad de píxeles tope 1,5.
 * - Se pausa con la pestaña oculta y queda quieto (un solo cuadro) con `prefers-reduced-motion`.
 * - Sin canvas (jsdom o un navegador viejo) no dibuja nada y no rompe.
 */
import { useEffect, useRef } from 'react'

const FPS = 24
const GRID = 28
/** píxeles por segundo que avanza la grilla y las velas */
const DRIFT = 6
const CANDLE_W = 7
const CANDLE_GAP = 9

type Candle = { o: number; c: number; h: number; l: number }

/** Una caminata al azar con forma de velas (decorativa: no son precios). */
function walk(n: number, seed = 7): Candle[] {
  let s = seed
  const rnd = () => {
    s = (s * 16807) % 2147483647
    return s / 2147483647
  }
  const out: Candle[] = []
  let p = 0.5
  for (let i = 0; i < n; i++) {
    const o = p
    p = Math.min(0.85, Math.max(0.15, p + (rnd() - 0.5) * 0.06 + Math.sin(i / 23) * 0.004))
    const c = p
    out.push({ o, c, h: Math.max(o, c) + rnd() * 0.025, l: Math.min(o, c) - rnd() * 0.025 })
  }
  return out
}

const CANDLES = walk(240)

const reducedMotion = () =>
  typeof window !== 'undefined' &&
  window.matchMedia?.('(prefers-reduced-motion: reduce)').matches === true

export function Backdrop() {
  const ref = useRef<HTMLCanvasElement>(null)

  useEffect(() => {
    const canvas = ref.current
    const ctx = canvas?.getContext('2d')
    if (!canvas || !ctx) return
    const still = reducedMotion()
    let w = 0
    let h = 0
    let fg = '#e4e6e9'
    let up = '#3fbf8c'
    let down = '#e0686a'

    const readColors = () => {
      const st = getComputedStyle(canvas)
      fg = st.getPropertyValue('--foreground').trim() || fg
      up = st.getPropertyValue('--chart-up').trim() || up
      down = st.getPropertyValue('--chart-down').trim() || down
    }
    const resize = () => {
      const dpr = Math.min(1.5, window.devicePixelRatio || 1)
      w = canvas.clientWidth
      h = canvas.clientHeight
      canvas.width = Math.round(w * dpr)
      canvas.height = Math.round(h * dpr)
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
      readColors()
    }

    const draw = (t: number) => {
      const shift = (t / 1000) * DRIFT
      ctx.clearRect(0, 0, w, h)
      // la grilla de puntos
      ctx.globalAlpha = 0.2
      ctx.fillStyle = fg
      const ox = -(shift % GRID)
      const oy = -((shift * 0.35) % GRID)
      for (let x = ox; x < w + GRID; x += GRID)
        for (let y = oy; y < h + GRID; y += GRID) ctx.fillRect(x, y, 1, 1)
      // las velas: una banda en el tercio de abajo, muy tenue
      const step = CANDLE_W + CANDLE_GAP
      const band = Math.min(260, h * 0.32)
      const top = h - band - 48
      const first = Math.floor(shift / step)
      const off = -(shift % step)
      for (let i = 0, x = off; x < w + step; i++, x += step) {
        const k = CANDLES[(first + i) % CANDLES.length]
        const y = (v: number) => top + (1 - v) * band
        const color = k.c >= k.o ? up : down
        ctx.globalAlpha = 0.12
        ctx.fillStyle = color
        ctx.fillRect(x + CANDLE_W / 2 - 0.5, y(k.h), 1, y(k.l) - y(k.h))
        ctx.globalAlpha = 0.09
        const y0 = y(Math.max(k.o, k.c))
        ctx.fillRect(x, y0, CANDLE_W, Math.max(1, y(Math.min(k.o, k.c)) - y0))
      }
      ctx.globalAlpha = 1
    }

    resize()
    let frame = 0
    let last = 0
    const tick = (t: number) => {
      frame = requestAnimationFrame(tick)
      if (t - last < 1000 / FPS) return
      last = t
      draw(t)
    }
    const start = () => {
      cancelAnimationFrame(frame)
      if (!document.hidden) frame = requestAnimationFrame(tick)
    }
    const onResize = () => {
      resize()
      draw(still ? 0 : performance.now())
    }
    // el tema cambia el color de los puntos: se vuelve a leer al cambiar `data-theme`
    const themeWatch = new MutationObserver(() => {
      readColors()
      if (still) draw(0)
    })
    themeWatch.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ['data-theme'],
    })
    window.addEventListener('resize', onResize)
    if (still) draw(0)
    else {
      start()
      document.addEventListener('visibilitychange', start)
    }
    return () => {
      cancelAnimationFrame(frame)
      themeWatch.disconnect()
      window.removeEventListener('resize', onResize)
      document.removeEventListener('visibilitychange', start)
    }
  }, [])

  return (
    <canvas
      ref={ref}
      aria-hidden="true"
      data-backdrop
      className="app-backdrop pointer-events-none fixed inset-0 -z-10 size-full"
    />
  )
}
