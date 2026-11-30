/**
 * Intro de ingreso (#989): ~6 s después de cada login, sobre el Inicio ya montado debajo.
 * Reemplaza al túnel de marcos de #414. Idea y dibujo propios, sin video, sonido ni recursos de
 * terceros; los colores salen de los tokens del tema oscuro (`index.css`).
 *
 * 1. Terminal CRT (barrido, brillo de fósforo, curvatura leve, parpadeo suave): un gestor de
 *    archivos de dos columnas con las carpetas de CFDsTrader y el mensaje de ingreso (hora UTC).
 * 2. La pantalla se desarma en bloques.
 * 3. Los bloques se juntan en un marco rectangular que brilla y late dos veces.
 * 4. El marco se abre como una puerta de dos hojas y se agranda hasta dejar ver la app.
 *
 * - Canvas 2D con requestAnimationFrame; DPR hasta 2; se detiene al desmontar.
 * - Clic, toque o cualquier tecla la saltean. Un temporizador la termina aunque no haya cuadros.
 * - Con `prefers-reduced-motion` no se anima: termina enseguida.
 * - Si algo falla al dibujar, termina: nunca bloquea la app.
 *
 * Es decoración: no muestra precios ni cifras de dinero y no calcula nada (CLAUDE.md §1).
 */
import { useEffect, useRef } from 'react'

import { utcStamp } from '@/lib/login-intro'

/** Tramos de la intro, en ms desde el comienzo. */
const POWER_MS = 280
const TYPE_END_MS = 1900
const DISSOLVE_MS = 2500
const GATHER_MS = 3300
const GATHER_DUR = 950
const PULSE_MS = 4250
const OPEN_MS = 5050
/** Duración total (hasta que la puerta termina de abrirse). */
export const LOGIN_INTRO_MS = 6100
/** Margen del temporizador de respaldo, por si el navegador no corre los cuadros. */
const SAFETY_MS = 500

const FOLDERS: readonly [string, string][] = [
  ['inicio/', 'punto de partida'],
  ['academia/', 'niveles y lecciones'],
  ['terminal/', 'mesa de simulación'],
  ['graficos/', 'velas cerradas'],
  ['backtest/', 'pruebas con costos'],
  ['laboratorio/', 'ideas en prueba'],
  ['investigacion/', 'hipótesis'],
  ['replay/', 'práctica vela a vela'],
  ['diario/', 'operaciones y notas'],
  ['noticias/', 'con hora real'],
]
const DETAIL = [
  'inicio/',
  '',
  'puertas a cada sección',
  'avisos del día',
  'tu progreso',
  '',
  'modo: simulación',
  'sin órdenes reales',
]

type Palette = { bg: string; fg: string; muted: string; amber: string; cyan: string; line: string }

const FALLBACK: Palette = {
  bg: '#0a0b0d',
  fg: '#e4e6e9',
  muted: '#959ba3',
  amber: '#f0b429',
  cyan: '#6fd0e4',
  line: '#c9ced6',
}

/** Lee los tokens del tema oscuro desde la capa (que lleva `data-theme="dark"`). */
function readPalette(el: Element | null): Palette {
  if (!el) return FALLBACK
  const css = getComputedStyle(el)
  const get = (name: string, fb: string) => css.getPropertyValue(name).trim() || fb
  return {
    bg: get('--background', FALLBACK.bg),
    fg: get('--foreground', FALLBACK.fg),
    muted: get('--muted-foreground', FALLBACK.muted),
    amber: get('--primary', FALLBACK.amber),
    cyan: get('--chart-mark', FALLBACK.cyan),
    line: get('--chart-line', FALLBACK.line),
  }
}

const clamp01 = (x: number) => Math.min(1, Math.max(0, x))
const smooth = (x: number) => {
  const q = clamp01(x)
  return q * q * (3 - 2 * q)
}
const easeIn = (x: number) => clamp01(x) ** 3
const easeOut = (x: number) => 1 - (1 - clamp01(x)) ** 3
/** Ruido determinístico en [0, 1): siempre el mismo dibujo. */
const hash = (n: number) => {
  const s = Math.sin(n * 127.1 + 311.7) * 43758.5453
  return s - Math.floor(s)
}

/** Un texto en la grilla de la terminal: columna, fila, color y desde qué carácter aparece. */
type Item = { col: number; row: number; text: string; color: keyof Palette; at: number }
type Box = { col: number; row: number; cols: number; rows: number; title: string; at: number }
type Screen = {
  cols: number
  rows: number
  items: Item[]
  boxes: Box[]
  /** fila resaltada de la lista (inicio/) y caracteres totales */
  hl: { col: number; row: number; cols: number }
  total: number
  prompt: { col: number; row: number; len: number }
}

/** Arma la pantalla: dos columnas si hay ancho, una sobre otra en el celular. */
function buildScreen(narrow: boolean, stamp: string): Screen {
  const items: Item[] = []
  const boxes: Box[] = []
  let at = 0
  const add = (col: number, row: number, text: string, color: keyof Palette) => {
    items.push({ col, row, text, color, at })
    at += text.length
  }
  const cols = narrow ? 34 : 66
  add(1, 0, 'CFDsTrader', 'amber')
  add(12, 0, '· terminal de estudio', 'muted')
  add(1, 1, 'ingreso correcto', 'fg')
  add(narrow ? 1 : 19, narrow ? 2 : 1, stamp, 'cyan')
  const top = narrow ? 4 : 3
  const leftW = narrow ? cols - 2 : 32
  boxes.push({ col: 1, row: top, cols: leftW, rows: FOLDERS.length + 2, title: '~/cfdstrader', at })
  FOLDERS.forEach(([name], i) => {
    add(3, top + 1 + i, name, i === 0 ? 'amber' : 'fg')
    add(leftW - 5, top + 1 + i, 'DIR', 'muted')
  })
  const rCol = narrow ? 1 : leftW + 2
  const rTop = narrow ? top + FOLDERS.length + 3 : top
  const rW = narrow ? cols - 2 : cols - rCol - 1
  const rRows = narrow ? DETAIL.length + 2 : FOLDERS.length + 2
  boxes.push({ col: rCol, row: rTop, cols: rW, rows: rRows, title: 'vista previa', at })
  DETAIL.forEach((line, i) => {
    if (line) add(rCol + 2, rTop + 1 + i, line, i === 0 ? 'amber' : i >= 6 ? 'cyan' : 'muted')
  })
  const pRow = rTop + rRows + 1
  add(1, pRow, '>', 'amber')
  const cmd = 'abrir inicio/'
  add(3, pRow, cmd, 'fg')
  return {
    cols,
    rows: pRow + 1,
    items,
    boxes,
    hl: { col: 2, row: top + 1, cols: leftW - 2 },
    total: at,
    prompt: { col: 3, row: pRow, len: cmd.length },
  }
}

type Layout = {
  /** rectángulo de la terminal en la pantalla (px del canvas) */
  x: number
  y: number
  w: number
  h: number
  font: number
  cw: number
  lh: number
  pad: number
}

function layoutFor(w: number, h: number, dpr: number, scr: Screen): Layout {
  const maxW = Math.min(w * 0.92, 980 * dpr)
  const maxH = h * 0.8
  const byW = maxW / (scr.cols * 0.6 + 2.4)
  const byH = maxH / (scr.rows * 1.5 + 2.4)
  const font = Math.max(9 * dpr, Math.min(18 * dpr, byW, byH))
  const cw = font * 0.6
  const lh = font * 1.5
  const pad = font * 1.2
  const tw = scr.cols * cw + pad * 2
  const th = scr.rows * lh + pad * 2
  return { x: (w - tw) / 2, y: (h - th) / 2, w: tw, h: th, font, cw, lh, pad }
}

const MONO =
  "'JetBrains Mono Variable', 'JetBrains Mono', ui-monospace, SFMono-Regular, Menlo, monospace"

/** Dibuja la terminal (sin efectos CRT) en el canvas de trabajo, con `shown` caracteres. */
function drawTerminal(
  ctx: CanvasRenderingContext2D,
  scr: Screen,
  L: Layout,
  pal: Palette,
  shown: number,
  cursorOn: boolean,
  hlOn: boolean,
) {
  ctx.setTransform(1, 0, 0, 1, 0, 0)
  ctx.clearRect(0, 0, L.w, L.h)
  ctx.font = `${L.font}px ${MONO}`
  ctx.textBaseline = 'middle'
  const cx = (col: number) => L.pad + col * L.cw
  const cy = (row: number) => L.pad + row * L.lh + L.lh / 2

  // marcos de las columnas (aparecen cuando empieza su listado)
  ctx.lineWidth = Math.max(1, L.font / 12)
  for (const b of scr.boxes) {
    if (shown < b.at) continue
    ctx.strokeStyle = pal.muted
    ctx.globalAlpha = 0.55
    const x = cx(b.col) - L.cw / 2
    const y = cy(b.row) - L.lh / 2 + L.lh / 2
    ctx.strokeRect(x, y, b.cols * L.cw, (b.rows - 1) * L.lh)
    ctx.globalAlpha = 1
    ctx.fillStyle = pal.bg
    const tx = cx(b.col + 1)
    ctx.fillRect(tx - L.cw * 0.4, y - L.lh / 2, (b.title.length + 0.8) * L.cw, L.lh)
    ctx.fillStyle = pal.muted
    ctx.fillText(b.title, tx, y)
  }

  if (hlOn) {
    ctx.fillStyle = pal.amber
    ctx.globalAlpha = 0.16
    ctx.fillRect(cx(scr.hl.col), cy(scr.hl.row) - L.lh / 2, scr.hl.cols * L.cw, L.lh)
    ctx.globalAlpha = 1
  }

  // texto con brillo de fósforo
  ctx.shadowBlur = L.font * 0.7
  for (const it of scr.items) {
    if (shown <= it.at) continue
    const text = it.text.slice(0, Math.max(0, shown - it.at))
    ctx.fillStyle = pal[it.color]
    ctx.shadowColor = pal[it.color]
    ctx.fillText(text, cx(it.col), cy(it.row))
  }
  ctx.shadowBlur = 0

  if (cursorOn) {
    const typing = shown < scr.total
    const last = scr.items.find((it) => shown > it.at && shown < it.at + it.text.length)
    const col = typing && last ? last.col + (shown - last.at) : scr.prompt.col + scr.prompt.len + 1
    const row = typing && last ? last.row : scr.prompt.row
    ctx.fillStyle = pal.amber
    ctx.fillRect(cx(col), cy(row) - L.lh * 0.36, L.cw * 0.9, L.lh * 0.72)
  }
}

/** Una partícula: un bloque de la pantalla que viaja al marco. */
type Bit = { sx: number; sy: number; tx: number; ty: number; d: number; vx: number; vy: number }

/**
 * Punto del perímetro del marco y su normal hacia afuera, desde el medio del lado izquierdo y en
 * sentido horario.
 */
function perimPoint(s: number, x: number, y: number, w: number, h: number) {
  const P = 2 * (w + h)
  let u = (((s % P) + P) % P) + h / 2
  if (u < h) return { x, y: y + h - u, nx: -1, ny: 0 }
  u -= h
  if (u < w) return { x: x + u, y, nx: 0, ny: -1 }
  u -= w
  if (u < h) return { x: x + w, y: y + u, nx: 1, ny: 0 }
  u -= h
  if (u < w) return { x: x + w - u, y: y + h, nx: 0, ny: 1 }
  u -= w
  return { x, y: y + h - u, nx: -1, ny: 0 }
}

/** Toma la pantalla de trabajo y la parte en bloques de color (agrupados por color). */
function sampleBits(
  work: HTMLCanvasElement,
  L: Layout,
  pal: Palette,
  frame: { x: number; y: number; w: number; h: number },
  block: number,
): Map<string, Bit[]> {
  const ctx = work.getContext('2d')
  const groups = new Map<string, Bit[]>()
  if (!ctx) return groups
  const W = work.width
  const H = work.height
  const data = ctx.getImageData(0, 0, W, H).data
  const palette: [string, number[]][] = (['amber', 'fg', 'muted', 'cyan'] as const).map((k) => [
    pal[k],
    hexRgb(pal[k]),
  ])
  const raw: { x: number; y: number; c: string; a: number }[] = []
  for (let by = 0; by < H; by += block)
    for (let bx = 0; bx < W; bx += block) {
      let best = 0
      let r = 0
      let g = 0
      let b = 0
      for (let oy = 1; oy < block; oy += Math.max(1, block >> 2))
        for (let ox = 1; ox < block; ox += Math.max(1, block >> 2)) {
          const px = Math.min(W - 1, bx + ox)
          const py = Math.min(H - 1, by + oy)
          const i = (py * W + px) * 4
          const a = data[i + 3]
          if (a > best) {
            best = a
            r = data[i]
            g = data[i + 1]
            b = data[i + 2]
          }
        }
      if (best < 90) continue
      let near = palette[0][0]
      let dist = Infinity
      for (const [name, [pr, pg, pb]] of palette) {
        const dd = (pr - r) ** 2 + (pg - g) ** 2 + (pb - b) ** 2
        if (dd < dist) {
          dist = dd
          near = name
        }
      }
      raw.push({ x: L.x + bx + block / 2, y: L.y + by + block / 2, c: near, a: best })
    }
  // tope de partículas para sostener 60 fps
  const MAX = 3200
  const stride = Math.max(1, raw.length / MAX)
  const kept: typeof raw = []
  for (let i = 0; i < raw.length; i += stride) kept.push(raw[Math.floor(i)])
  // cada bloque va al punto del perímetro que le toca por su ángulo (orden), repartidos parejo
  const fx = frame.x + frame.w / 2
  const fy = frame.y + frame.h / 2
  const order = kept
    .map((p, i) => ({ i, ang: Math.atan2(p.y - fy, p.x - fx) }))
    .sort((a, b) => a.ang - b.ang)
  const P = 2 * (frame.w + frame.h)
  order.forEach(({ i }, rank) => {
    const p = kept[i]
    const s = ((rank + 0.5) / order.length) * P
    const q = perimPoint(s, frame.x, frame.y, frame.w, frame.h)
    const j = (hash(i * 3.1) - 0.5) * block * 1.6
    const bit: Bit = {
      sx: p.x,
      sy: p.y,
      tx: q.x + q.nx * j,
      ty: q.y + q.ny * j,
      d: hash(i * 7.7) * 420,
      vx: (hash(i * 1.3) - 0.5) * block * 9,
      vy: (hash(i * 5.9) - 0.2) * block * 8,
    }
    const list = groups.get(p.c)
    if (list) list.push(bit)
    else groups.set(p.c, [bit])
  })
  return groups
}

function hexRgb(c: string): number[] {
  const m = /^#?([0-9a-f]{6})$/i.exec(c.trim())
  if (!m) return [200, 200, 200]
  const n = parseInt(m[1], 16)
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255]
}

const prefersReducedMotion = () =>
  typeof window !== 'undefined' &&
  window.matchMedia?.('(prefers-reduced-motion: reduce)').matches === true

export function LoginIntro({
  onDone,
  now = () => new Date(),
}: {
  onDone: () => void
  now?: () => Date
}) {
  const rootRef = useRef<HTMLDivElement>(null)
  const canvasRef = useRef<HTMLCanvasElement>(null)
  const hintRef = useRef<HTMLParagraphElement>(null)
  const onDoneRef = useRef(onDone)
  const finishRef = useRef<() => void>(() => onDoneRef.current())
  useEffect(() => {
    onDoneRef.current = onDone
  }, [onDone])
  const stampRef = useRef<string | null>(null)
  stampRef.current ??= utcStamp(now())

  useEffect(() => {
    let finished = false
    let raf = 0
    const finish = () => {
      if (finished) return
      finished = true
      cancelAnimationFrame(raf)
      onDoneRef.current()
    }
    finishRef.current = finish
    if (prefersReducedMotion()) {
      finish()
      return
    }

    const canvas = canvasRef.current
    let ctx: CanvasRenderingContext2D | null = null
    try {
      ctx = canvas?.getContext('2d') ?? null
    } catch {
      ctx = null
    }
    const work = typeof document !== 'undefined' ? document.createElement('canvas') : null
    let wctx: CanvasRenderingContext2D | null = null
    try {
      wctx = ctx && work ? work.getContext('2d', { willReadFrequently: true }) : null
    } catch {
      wctx = null
    }
    const pal = readPalette(rootRef.current)
    const stamp = stampRef.current ?? ''

    let w = 1
    let h = 1
    let dpr = 1
    let scr = buildScreen(false, stamp)
    let L = layoutFor(1, 1, 1, scr)
    let scan: CanvasPattern | null = null
    let workKey = ''
    let bits: Map<string, Bit[]> | null = null
    let frame = { x: 0, y: 0, w: 0, h: 0 }
    let block = 6

    const resize = () => {
      if (!canvas || !ctx) return
      dpr = Math.min(2, window.devicePixelRatio || 1)
      w = Math.max(1, Math.round(window.innerWidth * dpr))
      h = Math.max(1, Math.round(window.innerHeight * dpr))
      canvas.width = w
      canvas.height = h
      scr = buildScreen(window.innerWidth < 640, stamp)
      L = layoutFor(w, h, dpr, scr)
      if (work) {
        work.width = Math.ceil(L.w)
        work.height = Math.ceil(L.h)
      }
      workKey = ''
      bits = null
      block = Math.max(3 * dpr, Math.round(L.font * 0.42))
      // el marco sigue la forma de la pantalla (apaisado o vertical en el celular)
      const portrait = h > w * 1.2
      const fw = portrait ? w * 0.72 : Math.min(w * 0.66, 760 * dpr)
      const fh = Math.min(fw * (portrait ? 1.45 : 0.62), h * 0.56)
      frame = { x: (w - fw) / 2, y: (h - fh) / 2, w: fw, h: fh }
      // líneas de barrido: un patrón de 3 px (en px del dispositivo, hasta DPR 2)
      const tile = document.createElement('canvas')
      tile.width = 1
      tile.height = Math.round(3 * dpr)
      const tctx = tile.getContext('2d')
      if (tctx) {
        tctx.fillStyle = 'rgba(0,0,0,0.55)'
        tctx.fillRect(0, 0, 1, Math.max(1, Math.round(dpr)))
        scan = ctx.createPattern(tile, 'repeat')
      }
    }

    const paintWork = (t: number) => {
      if (!wctx) return
      const shown = Math.floor(clamp01((t - POWER_MS) / (TYPE_END_MS - POWER_MS)) * scr.total)
      const cursorOn = Math.floor(t / 260) % 2 === 0
      const hlOn = shown >= scr.total
      const key = `${shown}|${cursorOn}|${hlOn}`
      if (key === workKey) return
      workKey = key
      drawTerminal(wctx, scr, L, pal, shown, cursorOn, hlOn)
    }

    /** Fase 1: la terminal con barrido, curvatura, viñeta y parpadeo. */
    const drawCrt = (c: CanvasRenderingContext2D, t: number, alpha: number) => {
      if (!work) return
      const power = smooth(t / POWER_MS)
      const flicker = 0.95 + 0.05 * Math.sin(t * 0.031) * Math.sin(t * 0.017 + 1)
      c.save()
      c.globalAlpha = alpha * flicker
      // encendido: una línea que se abre en alto
      const openH = Math.max(2 * dpr, L.h * power)
      const oy = L.y + (L.h - openH) / 2
      c.beginPath()
      c.roundRect(L.x - L.pad * 0.4, oy, L.w + L.pad * 0.8, openH, L.font * 0.9)
      c.clip()
      c.fillStyle = pal.bg
      c.fillRect(L.x - L.pad, oy, L.w + L.pad * 2, openH)
      // curvatura leve: cada franja se angosta hacia arriba y hacia abajo
      const STRIP = Math.max(2, Math.round(2 * dpr))
      for (let y = 0; y < L.h; y += STRIP) {
        const ny = (y + STRIP / 2) / L.h - 0.5
        const sx = 1 - 0.05 * (ny * 2) ** 2
        const dw = L.w * sx
        const dy = L.y + (L.h - openH) / 2 + y * (openH / L.h)
        c.drawImage(
          work,
          0,
          y,
          L.w,
          STRIP,
          L.x + (L.w - dw) / 2,
          dy,
          dw,
          STRIP * (openH / L.h) + 0.5,
        )
      }
      // barrido y una banda de refresco que baja despacio
      if (scan) {
        c.fillStyle = scan
        c.fillRect(L.x - L.pad, oy, L.w + L.pad * 2, openH)
      }
      const band = L.y + ((t * 0.32 * dpr) % (L.h * 1.4)) - L.h * 0.2
      const g = c.createLinearGradient(0, band - 40 * dpr, 0, band + 40 * dpr)
      g.addColorStop(0, 'rgba(255,255,255,0)')
      g.addColorStop(0.5, 'rgba(255,255,255,0.035)')
      g.addColorStop(1, 'rgba(255,255,255,0)')
      c.fillStyle = g
      c.fillRect(L.x - L.pad, band - 40 * dpr, L.w + L.pad * 2, 80 * dpr)
      // viñeta del tubo
      const v = c.createRadialGradient(
        L.x + L.w / 2,
        L.y + L.h / 2,
        Math.min(L.w, L.h) * 0.35,
        L.x + L.w / 2,
        L.y + L.h / 2,
        Math.max(L.w, L.h) * 0.75,
      )
      v.addColorStop(0, 'rgba(0,0,0,0)')
      v.addColorStop(1, 'rgba(0,0,0,0.55)')
      c.fillStyle = v
      c.fillRect(L.x - L.pad, oy, L.w + L.pad * 2, openH)
      // brillo del encendido
      if (power < 1) {
        c.fillStyle = pal.fg
        c.globalAlpha = alpha * (1 - power) * 0.6
        c.fillRect(L.x, oy, L.w, openH)
      }
      c.restore()
    }

    /** Fases 2 y 3: los bloques se sueltan, viajan y forman el marco. */
    const drawBits = (c: CanvasRenderingContext2D, t: number) => {
      if (!bits) return
      const fadeIn = clamp01((t - DISSOLVE_MS) / 220)
      const fadeOut = 1 - smooth((t - PULSE_MS + 150) / 450)
      if (fadeOut <= 0) return
      c.save()
      c.globalCompositeOperation = 'lighter'
      const size = block * 0.82
      for (const [color, list] of bits) {
        c.fillStyle = color
        for (const b of list) {
          const loose = clamp01((t - DISSOLVE_MS - b.d * 0.6) / 700)
          const g = easeOut((t - GATHER_MS - b.d * 0.5) / GATHER_DUR)
          const dx = b.sx + b.vx * loose * (1 - g) * loose
          const dy = b.sy + b.vy * loose * loose * (1 - g)
          const x = dx + (b.tx - dx) * g
          const y = dy + (b.ty - dy) * g
          c.globalAlpha = fadeIn * fadeOut * (0.55 + 0.45 * g)
          c.fillRect(x - size / 2, y - size / 2, size, size)
        }
      }
      c.restore()
    }

    /** Fases 3 y 4: el marco que late y después se abre como una puerta. */
    const drawFrame = (c: CanvasRenderingContext2D, t: number) => {
      const appear = smooth((t - GATHER_MS - GATHER_DUR * 0.7) / 300)
      if (appear <= 0) return
      // dos latidos entre PULSE_MS y OPEN_MS
      const pp = clamp01((t - PULSE_MS) / (OPEN_MS - PULSE_MS))
      const beat = t >= PULSE_MS && t < OPEN_MS ? Math.sin(pp * Math.PI * 2) ** 2 : 0
      const open = clamp01((t - OPEN_MS) / (LOGIN_INTRO_MS - OPEN_MS))
      const zoom = 1 + easeIn(open) * Math.max(w / frame.w, h / frame.h) * 1.6
      const fw = frame.w * zoom
      const fh = frame.h * zoom
      const fx = (w - fw) / 2
      const fy = (h - fh) / 2
      c.save()
      if (open > 0) {
        // la app se ve por el hueco: afuera del marco, fondo; adentro, dos hojas que giran
        c.clearRect(0, 0, w, h)
        c.fillStyle = pal.bg
        c.fillRect(0, 0, w, fy)
        c.fillRect(0, fy + fh, w, h - fy - fh)
        c.fillRect(0, fy, fx, fh)
        c.fillRect(fx + fw, fy, w - fx - fw, fh)
        const leaf = (fw / 2) * Math.cos((easeOut(open * 1.25) * Math.PI) / 2)
        if (leaf > 0.5) {
          c.fillStyle = pal.bg
          c.fillRect(fx, fy, leaf, fh)
          c.fillRect(fx + fw - leaf, fy, leaf, fh)
          c.strokeStyle = pal.amber
          c.globalAlpha = 0.5 * (1 - open)
          c.lineWidth = 2 * dpr
          c.beginPath()
          c.moveTo(fx + leaf, fy)
          c.lineTo(fx + leaf, fy + fh)
          c.moveTo(fx + fw - leaf, fy)
          c.lineTo(fx + fw - leaf, fy + fh)
          c.stroke()
        }
      }
      c.globalAlpha = appear * (1 - smooth((open - 0.55) / 0.45))
      c.strokeStyle = pal.amber
      c.shadowColor = pal.amber
      c.lineWidth = (2.5 + 2 * beat) * dpr
      c.shadowBlur = (14 + 26 * beat) * dpr
      c.strokeRect(fx, fy, fw, fh)
      c.shadowBlur = 0
      c.lineWidth = 1 * dpr
      c.strokeStyle = pal.fg
      c.globalAlpha *= 0.5 + 0.5 * beat
      c.strokeRect(fx, fy, fw, fh)
      c.restore()
    }

    const step = (nowMs: number) => {
      if (finished) return
      const t = nowMs - start
      try {
        if (ctx) {
          if (t < OPEN_MS) {
            ctx.setTransform(1, 0, 0, 1, 0, 0)
            ctx.globalAlpha = 1
            ctx.fillStyle = pal.bg
            ctx.fillRect(0, 0, w, h)
          }
          if (t < DISSOLVE_MS + 260) {
            paintWork(Math.min(t, DISSOLVE_MS))
            drawCrt(ctx, t, 1 - clamp01((t - DISSOLVE_MS) / 260))
          }
          if (t >= DISSOLVE_MS && !bits && work) {
            paintWork(DISSOLVE_MS)
            bits = sampleBits(work, L, pal, frame, block)
          }
          if (t >= DISSOLVE_MS) drawBits(ctx, t)
          drawFrame(ctx, t)
          if (rootRef.current && t >= OPEN_MS) rootRef.current.style.background = 'transparent'
        }
        if (hintRef.current) {
          hintRef.current.style.opacity = String(
            clamp01((t - 400) / 400) * (1 - clamp01((t - OPEN_MS) / 300)),
          )
        }
      } catch {
        return finish()
      }
      if (t >= LOGIN_INTRO_MS) return finish()
      raf = requestAnimationFrame(step)
    }

    try {
      if (ctx) {
        resize()
        window.addEventListener('resize', resize)
      }
    } catch {
      ctx = null
    }
    const start = performance.now()
    raf = requestAnimationFrame(step)
    const safety = window.setTimeout(finish, LOGIN_INTRO_MS + SAFETY_MS)
    // cualquier tecla la saltea (la escucha es de la ventana: el foco puede estar en cualquier lado)
    const onKey = () => finish()
    window.addEventListener('keydown', onKey)

    return () => {
      finished = true
      cancelAnimationFrame(raf)
      window.clearTimeout(safety)
      window.removeEventListener('keydown', onKey)
      window.removeEventListener('resize', resize)
    }
  }, [])

  return (
    <div
      ref={rootRef}
      data-testid="login-intro"
      data-theme="dark"
      aria-hidden="true"
      onPointerDown={() => finishRef.current()}
      className="fixed inset-0 z-[100] cursor-pointer bg-background select-none"
    >
      <canvas ref={canvasRef} className="absolute inset-0 block h-full w-full" />
      <p
        ref={hintRef}
        className="pointer-events-none absolute inset-x-4 bottom-[max(1.5rem,env(safe-area-inset-bottom))] text-center font-mono text-xs text-muted-foreground opacity-0"
      >
        Tocá o presioná una tecla para saltar
      </p>
    </div>
  )
}

export default LoginIntro
