/**
 * Intro de ingreso (#989, en alta resolución, más larga y con túnel desde #1029): ~10 s
 * después de cada login, sobre el Inicio ya montado debajo. Idea y dibujo propios, sin video,
 * sonido ni recursos de terceros. Fondo negro puro todo el tiempo; acento cian.
 *
 * 1. Terminal CRT (barrido, brillo de fósforo, curvatura leve, parpadeo suave): un gestor de
 *    archivos de dos columnas con las carpetas de CFDsTrader y el mensaje de ingreso (hora UTC).
 * 2. La pantalla se desarma en píxeles que quedan flotando.
 * 3. Un campo de velas de ejemplo se arma vela a vela, con la leyenda "simulación, no promesas".
 * 4. Píxeles y velas se juntan en un cuadrado que brilla y late.
 * 5. Túnel: la cámara atraviesa el cuadrado y vuela por cuadrados anidados; cada uno se arma con
 *    píxeles sueltos mientras se acerca.
 * 6. El último cuadrado queda quieto: un barrido con un corte de señal, y se abre como una puerta
 *    de dos hojas hasta dejar ver la app.
 *
 * - Canvas 2D a la resolución del dispositivo (DPR hasta 3) con requestAnimationFrame; grilla de
 *   píxeles fina y alineada a píxeles enteros. Se detiene al desmontar.
 * - Toda la línea de tiempo sale de una sola constante: `LOGIN_INTRO_MS`.
 * - Clic, toque, Esc o cualquier tecla la saltean. Un temporizador la termina aunque no haya cuadros.
 * - Con `prefers-reduced-motion` no se anima: termina enseguida.
 * - Si algo falla al dibujar, termina: nunca bloquea la app.
 *
 * Es decoración: no muestra precios ni cifras de dinero y no calcula nada (CLAUDE.md §1). Las
 * velas son un dibujo fijo de ejemplo, no datos.
 */
import { useEffect, useRef } from 'react'

import { utcStamp } from '@/lib/login-intro'

/** Duración total (hasta que la puerta termina de abrirse). Todo lo demás se deriva de acá. */
export const LOGIN_INTRO_MS = 10_000
const at = (f: number) => Math.round(LOGIN_INTRO_MS * f)
/** Tramos de la intro, en ms desde el comienzo. */
const POWER_MS = at(0.03)
const TYPE_END_MS = at(0.2)
const DISSOLVE_MS = at(0.24)
const CANDLES_MS = at(0.26)
const CANDLES_END_MS = at(0.42)
const GATHER_MS = at(0.44)
const GATHER_DUR = at(0.09)
const PULSE_MS = at(0.53)
const TUNNEL_MS = at(0.57)
const TUNNEL_END_MS = at(0.87)
const OPEN_MS = at(0.92)
/** Margen del temporizador de respaldo, por si el navegador no corre los cuadros. */
const SAFETY_MS = 500
/** Cuadrados del túnel después del primero, y separación en profundidad. */
const TUNNEL_SQUARES = 4
const TUNNEL_GAP = 0.9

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
const CAPTION = 'velas de ejemplo · simulación, no promesas'

type Palette = { bg: string; fg: string; muted: string; accent: string; soft: string }

/** Negro puro y cian propios de la intro; texto y grises desde el tema oscuro. */
const FALLBACK: Palette = {
  bg: '#000000',
  fg: '#e4e6e9',
  muted: '#959ba3',
  accent: '#00e5ff',
  soft: '#9ef3ff',
}

/** Lee los tokens del tema oscuro desde la capa (que lleva `data-theme="dark"`). */
function readPalette(el: Element | null): Palette {
  if (!el) return FALLBACK
  const css = getComputedStyle(el)
  const get = (name: string, fb: string) => css.getPropertyValue(name).trim() || fb
  return {
    ...FALLBACK,
    fg: get('--foreground', FALLBACK.fg),
    muted: get('--muted-foreground', FALLBACK.muted),
  }
}

const clamp01 = (x: number) => Math.min(1, Math.max(0, x))
const smooth = (x: number) => {
  const q = clamp01(x)
  return q * q * (3 - 2 * q)
}
const easeIn = (x: number) => clamp01(x) ** 3
const easeOut = (x: number) => 1 - (1 - clamp01(x)) ** 3
const easeInOut = (x: number) => {
  const q = clamp01(x)
  return q < 0.5 ? 4 * q ** 3 : 1 - (-2 * q + 2) ** 3 / 2
}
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
  add(1, 0, 'CFDsTrader', 'accent')
  add(12, 0, '· terminal de estudio', 'muted')
  add(1, 1, 'ingreso correcto', 'fg')
  add(narrow ? 1 : 19, narrow ? 2 : 1, stamp, 'soft')
  const top = narrow ? 4 : 3
  const leftW = narrow ? cols - 2 : 32
  boxes.push({ col: 1, row: top, cols: leftW, rows: FOLDERS.length + 2, title: '~/cfdstrader', at })
  FOLDERS.forEach(([name], i) => {
    add(3, top + 1 + i, name, i === 0 ? 'accent' : 'fg')
    add(leftW - 5, top + 1 + i, 'DIR', 'muted')
  })
  const rCol = narrow ? 1 : leftW + 2
  const rTop = narrow ? top + FOLDERS.length + 3 : top
  const rW = narrow ? cols - 2 : cols - rCol - 1
  const rRows = narrow ? DETAIL.length + 2 : FOLDERS.length + 2
  boxes.push({ col: rCol, row: rTop, cols: rW, rows: rRows, title: 'vista previa', at })
  DETAIL.forEach((line, i) => {
    if (line) add(rCol + 2, rTop + 1 + i, line, i === 0 ? 'accent' : i >= 6 ? 'soft' : 'muted')
  })
  const pRow = rTop + rRows + 1
  add(1, pRow, '>', 'accent')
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
  // tamaño de letra en px enteros del dispositivo: texto nítido
  const font = Math.round(Math.max(9 * dpr, Math.min(18 * dpr, byW, byH)))
  const cw = font * 0.6
  const lh = Math.round(font * 1.5)
  const pad = Math.round(font * 1.2)
  const tw = Math.ceil(scr.cols * cw + pad * 2)
  const th = scr.rows * lh + pad * 2
  return {
    x: Math.round((w - tw) / 2),
    y: Math.round((h - th) / 2),
    w: tw,
    h: th,
    font,
    cw,
    lh,
    pad,
  }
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
  const cx = (col: number) => Math.round(L.pad + col * L.cw)
  const cy = (row: number) => Math.round(L.pad + row * L.lh + L.lh / 2)

  // marcos de las columnas (aparecen cuando empieza su listado)
  const lw = Math.max(1, Math.round(L.font / 14))
  ctx.lineWidth = lw
  for (const b of scr.boxes) {
    if (shown < b.at) continue
    ctx.strokeStyle = pal.muted
    ctx.globalAlpha = 0.55
    // medio trazo de corrimiento: la línea cae justo sobre los píxeles
    const x = Math.round(cx(b.col) - L.cw / 2) + lw / 2
    const y = cy(b.row) + lw / 2
    ctx.strokeRect(x, y, Math.round(b.cols * L.cw), (b.rows - 1) * L.lh)
    ctx.globalAlpha = 1
    ctx.fillStyle = pal.bg
    const tx = cx(b.col + 1)
    ctx.fillRect(tx - L.cw * 0.4, y - L.lh / 2, (b.title.length + 0.8) * L.cw, L.lh)
    ctx.fillStyle = pal.muted
    ctx.fillText(b.title, tx, y)
  }

  if (hlOn) {
    ctx.fillStyle = pal.accent
    ctx.globalAlpha = 0.14
    ctx.fillRect(cx(scr.hl.col), cy(scr.hl.row) - L.lh / 2, scr.hl.cols * L.cw, L.lh)
    ctx.globalAlpha = 1
  }

  // texto con brillo de fósforo: un halo suave debajo y el trazo nítido encima
  for (const pass of [0, 1]) {
    ctx.shadowBlur = pass === 0 ? L.font * 0.6 : 0
    for (const it of scr.items) {
      if (shown <= it.at) continue
      const text = it.text.slice(0, Math.max(0, shown - it.at))
      ctx.fillStyle = pal[it.color]
      ctx.shadowColor = pal[it.color]
      ctx.globalAlpha = pass === 0 ? 0.55 : 1
      ctx.fillText(text, cx(it.col), cy(it.row))
    }
  }
  ctx.shadowBlur = 0
  ctx.globalAlpha = 1

  if (cursorOn) {
    const typing = shown < scr.total
    const last = scr.items.find((it) => shown > it.at && shown < it.at + it.text.length)
    const col = typing && last ? last.col + (shown - last.at) : scr.prompt.col + scr.prompt.len + 1
    const row = typing && last ? last.row : scr.prompt.row
    ctx.fillStyle = pal.accent
    ctx.fillRect(
      cx(col),
      Math.round(cy(row) - L.lh * 0.36),
      Math.round(L.cw * 0.9),
      Math.round(L.lh * 0.72),
    )
  }
}

/** Un punto suelto antes de repartirle su lugar en el cuadrado. */
type Raw = { x: number; y: number; c: string; born: number; drift: boolean }
/** Una partícula: un píxel de la pantalla o de una vela que viaja al cuadrado. */
type Bit = {
  sx: number
  sy: number
  tx: number
  ty: number
  d: number
  vx: number
  vy: number
  born: number
  drift: boolean
}
type Rect = { x: number; y: number; w: number; h: number }

/**
 * Punto del perímetro del cuadrado y su normal hacia afuera, desde el medio del lado izquierdo y
 * en sentido horario.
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

function hexRgb(c: string): number[] {
  const m = /^#?([0-9a-f]{6})$/i.exec(c.trim())
  if (!m) return [200, 200, 200]
  const n = parseInt(m[1], 16)
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255]
}

/** Toma la pantalla de trabajo y la parte en píxeles de color. */
function sampleTerminal(
  work: HTMLCanvasElement,
  L: Layout,
  pal: Palette,
  cell: number,
  born: number,
): Raw[] {
  const ctx = work.getContext('2d')
  if (!ctx) return []
  const W = work.width
  const H = work.height
  const data = ctx.getImageData(0, 0, W, H).data
  const palette: [string, number[]][] = (['accent', 'fg', 'muted', 'soft'] as const).map((k) => [
    pal[k],
    hexRgb(pal[k]),
  ])
  const raw: Raw[] = []
  const inner = Math.max(1, cell >> 2)
  for (let by = 0; by < H; by += cell)
    for (let bx = 0; bx < W; bx += cell) {
      let best = 0
      let r = 0
      let g = 0
      let b = 0
      for (let oy = 0; oy < cell; oy += inner)
        for (let ox = 0; ox < cell; ox += inner) {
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
      raw.push({ x: L.x + bx + cell / 2, y: L.y + by + cell / 2, c: near, born, drift: true })
    }
  // tope de partículas para sostener 60 fps
  const MAX = 5200
  const stride = Math.max(1, raw.length / MAX)
  const kept: Raw[] = []
  for (let i = 0; i < raw.length; i += stride) kept.push(raw[Math.floor(i)])
  return kept
}

/** Velas de ejemplo (un camino al azar fijo) dentro del cuadrado, en píxeles de la grilla. */
function buildCandles(frame: Rect, pal: Palette, cell: number): Raw[] {
  const out: Raw[] = []
  const x0 = frame.x + frame.w * 0.08
  const x1 = frame.x + frame.w * 0.92
  const y0 = frame.y + frame.h * 0.12
  const y1 = frame.y + frame.h * 0.78
  const BODY = 3
  const STEP = BODY + 2
  const n = Math.max(6, Math.floor((x1 - x0) / cell / STEP))
  const bars: { o: number; c: number; hi: number; lo: number }[] = []
  let p = 0
  for (let i = 0; i < n; i++) {
    const o = p
    const c = p * 0.85 + (hash(i * 2.3 + 1) - 0.5) * 2.2
    bars.push({
      o,
      c,
      hi: Math.max(o, c) + hash(i * 4.1) * 0.9,
      lo: Math.min(o, c) - hash(i * 6.7) * 0.9,
    })
    p = c
  }
  const lo = Math.min(...bars.map((b) => b.lo))
  const hi = Math.max(...bars.map((b) => b.hi))
  const row = (v: number) => Math.round((y1 - ((v - lo) / (hi - lo || 1)) * (y1 - y0)) / cell)
  const gx0 = Math.round((x0 + (x1 - x0 - n * STEP * cell) / 2) / cell)
  const span = CANDLES_END_MS - CANDLES_MS - 300
  const GROW = 260
  bars.forEach((b, i) => {
    const start = CANDLES_MS + (i / n) * span
    const color = b.c >= b.o ? pal.accent : pal.muted
    const ro = row(b.o)
    let rc = row(b.c)
    if (rc === ro) rc = ro - 1
    const dir = rc < ro ? -1 : 1
    const len = Math.abs(rc - ro)
    const gx = gx0 + i * STEP
    // cuerpo: crece desde la apertura hacia el cierre
    for (let k = 0; k <= len; k++)
      for (let bx = 0; bx < BODY; bx++)
        out.push({
          x: (gx + bx) * cell + cell / 2,
          y: (ro + dir * k) * cell + cell / 2,
          c: color,
          born: start + (k / (len + 1)) * GROW,
          drift: false,
        })
    // mecha, después del cuerpo
    const top = Math.min(ro, rc)
    const bot = Math.max(ro, rc)
    for (let r = row(b.hi); r <= row(b.lo); r++) {
      if (r >= top && r <= bot) continue
      out.push({
        x: (gx + 1) * cell + cell / 2,
        y: r * cell + cell / 2,
        c: color,
        born: start + GROW * 0.8 + Math.abs(r - (top + bot) / 2) * 6,
        drift: false,
      })
    }
  })
  return out
}

/** Reparte cada punto en el perímetro del cuadrado según su ángulo (parejo, sin cruces). */
function assignTargets(raw: Raw[], frame: Rect, cell: number): Map<string, Bit[]> {
  const groups = new Map<string, Bit[]>()
  const fx = frame.x + frame.w / 2
  const fy = frame.y + frame.h / 2
  const order = raw
    .map((p, i) => ({ i, ang: Math.atan2(p.y - fy, p.x - fx) }))
    .sort((a, b) => a.ang - b.ang)
  const P = 2 * (frame.w + frame.h)
  order.forEach(({ i }, rank) => {
    const p = raw[i]
    const s = ((rank + 0.5) / order.length) * P
    const q = perimPoint(s, frame.x, frame.y, frame.w, frame.h)
    const j = Math.round((hash(i * 3.1) - 0.5) * 3) * cell
    const bit: Bit = {
      sx: p.x,
      sy: p.y,
      tx: q.x + q.nx * j,
      ty: q.y + q.ny * j,
      d: hash(i * 7.7) * 420,
      vx: p.drift ? (hash(i * 1.3) - 0.5) * cell * 16 : 0,
      vy: p.drift ? (hash(i * 5.9) - 0.25) * cell * 14 : 0,
      born: p.born,
      drift: p.drift,
    }
    const list = groups.get(p.c)
    if (list) list.push(bit)
    else groups.set(p.c, [bit])
  })
  return groups
}

/** Píxel de un cuadrado del túnel: lugar en el borde (en lados) y desde dónde llega. */
type TPix = { ux: number; uy: number; ox: number; oy: number; c: 0 | 1 }

function buildTunnel(side: number, cell: number): TPix[][] {
  const per = Math.max(24, Math.round((4 * side) / cell))
  const squares: TPix[][] = []
  for (let k = 1; k <= TUNNEL_SQUARES; k++) {
    const list: TPix[] = []
    for (let i = 0; i < per; i++) {
      const s = (i / per) * 4
      const edge = Math.floor(s)
      const f = s - edge - 0.5
      const ux = edge === 0 ? f : edge === 1 ? 0.5 : edge === 2 ? -f : -0.5
      const uy = edge === 0 ? -0.5 : edge === 1 ? f : edge === 2 ? 0.5 : -f
      const seed = k * 1000 + i
      const ang = hash(seed * 1.7) * Math.PI * 2
      const rad = 0.25 + hash(seed * 2.9) * 0.9
      list.push({
        ux,
        uy,
        ox: Math.cos(ang) * rad,
        oy: Math.sin(ang) * rad,
        c: hash(seed * 4.3) < 0.14 ? 1 : 0,
      })
    }
    squares.push(list)
  }
  return squares
}

/** Contorno del cuadrado con brillo cian y un filo claro encima. */
function strokeSquare(
  c: CanvasRenderingContext2D,
  pal: Palette,
  x: number,
  y: number,
  s: number,
  dpr: number,
  glow: number,
  alpha: number,
) {
  if (alpha <= 0) return
  c.save()
  c.globalAlpha = alpha
  c.strokeStyle = pal.accent
  c.shadowColor = pal.accent
  c.lineWidth = (2.5 + 2 * glow) * dpr
  c.shadowBlur = (14 + 26 * glow) * dpr
  c.strokeRect(x, y, s, s)
  c.shadowBlur = 0
  c.lineWidth = Math.max(1, Math.round(dpr))
  c.strokeStyle = pal.fg
  c.globalAlpha = alpha * (0.45 + 0.55 * glow)
  c.strokeRect(x, y, s, s)
  c.restore()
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
    let candles: Raw[] = []
    let tunnel: TPix[][] = []
    let frame: Rect = { x: 0, y: 0, w: 0, h: 0 }
    let cell = 3

    const resize = () => {
      if (!canvas || !ctx) return
      dpr = Math.min(3, window.devicePixelRatio || 1)
      w = Math.max(1, Math.round(window.innerWidth * dpr))
      h = Math.max(1, Math.round(window.innerHeight * dpr))
      canvas.width = w
      canvas.height = h
      ctx.imageSmoothingQuality = 'high'
      scr = buildScreen(window.innerWidth < 640, stamp)
      L = layoutFor(w, h, dpr, scr)
      if (work) {
        work.width = Math.ceil(L.w)
        work.height = Math.ceil(L.h)
      }
      workKey = ''
      bits = null
      // grilla de píxeles fina (la mitad que antes), en px enteros del dispositivo
      cell = Math.max(2, Math.round(Math.max(1.5 * dpr, L.font * 0.21)))
      // el cuadrado, alineado a la grilla
      const side = Math.round(Math.min(w * 0.7, h * 0.56, 640 * dpr) / cell) * cell
      const fx = Math.round((w - side) / 2 / cell) * cell
      const fy = Math.round((h - side) / 2 / cell) * cell
      frame = { x: fx, y: fy, w: side, h: side }
      candles = buildCandles(frame, pal, cell)
      tunnel = buildTunnel(side, cell)
      // líneas de barrido finas: 1 px oscuro cada 2 px CSS
      const tile = document.createElement('canvas')
      tile.width = 1
      tile.height = Math.max(2, Math.round(2 * dpr))
      const tctx = tile.getContext('2d')
      if (tctx) {
        tctx.fillStyle = 'rgba(0,0,0,0.45)'
        tctx.fillRect(0, 0, 1, Math.max(1, Math.round(dpr / 2)))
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
      const flicker = 0.96 + 0.04 * Math.sin(t * 0.031) * Math.sin(t * 0.017 + 1)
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
      // curvatura leve: cada franja (1 px CSS) se angosta hacia arriba y hacia abajo
      const STRIP = Math.max(1, Math.round(dpr))
      for (let y = 0; y < L.h; y += STRIP) {
        const ny = (y + STRIP / 2) / L.h - 0.5
        const sx = 1 - 0.04 * (ny * 2) ** 2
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

    /** Fases 2 a 4: los píxeles flotan, las velas se arman y todo forma el cuadrado. */
    const drawBits = (c: CanvasRenderingContext2D, t: number) => {
      if (!bits) return
      const fadeOut = 1 - smooth((t - PULSE_MS + 150) / 450)
      if (fadeOut <= 0) return
      const dim = 1 - 0.78 * smooth((t - CANDLES_MS) / 600)
      c.save()
      c.globalCompositeOperation = 'lighter'
      const size = Math.max(1, Math.round(cell * 0.8))
      const half = size / 2
      for (const [color, list] of bits) {
        c.fillStyle = color
        for (const b of list) {
          if (t < b.born) continue
          const g = easeInOut((t - GATHER_MS - b.d * 0.5) / GATHER_DUR)
          let x = b.sx
          let y = b.sy
          let a: number
          if (b.drift) {
            const loose = easeOut((t - DISSOLVE_MS - b.d * 0.6) / 900)
            const wob = loose * (1 - g) * cell * 1.5
            x += b.vx * loose * (1 - g) + Math.sin(t * 0.0011 + b.d) * wob
            y += b.vy * loose * (1 - g) + Math.cos(t * 0.0009 + b.d * 1.3) * wob
            a = clamp01((t - DISSOLVE_MS) / 220) * (dim + (1 - dim) * g)
          } else {
            a = clamp01((t - b.born) / 120)
          }
          x += (b.tx - x) * g
          y += (b.ty - y) * g
          c.globalAlpha = a * fadeOut * (0.6 + 0.4 * g)
          c.fillRect(Math.round(x - half), Math.round(y - half), size, size)
        }
      }
      c.restore()
    }

    /** Leyenda de las velas: se escribe mientras crecen y se apaga al juntarse. */
    const drawCaption = (c: CanvasRenderingContext2D, t: number) => {
      const a = smooth((t - CANDLES_MS) / 300) * (1 - smooth((t - GATHER_MS) / 300))
      if (a <= 0) return
      const n = Math.floor(clamp01((t - CANDLES_MS - 200) / 1100) * CAPTION.length)
      const fs = Math.round(Math.max(10 * dpr, L.font * 0.8))
      c.save()
      c.globalAlpha = a
      c.font = `${fs}px ${MONO}`
      c.textAlign = 'center'
      c.textBaseline = 'middle'
      c.fillStyle = pal.muted
      c.fillText(
        CAPTION.slice(0, n),
        Math.round(frame.x + frame.w / 2),
        Math.round(frame.y + frame.h * 0.9),
      )
      c.restore()
    }

    /** Fase 5: la cámara vuela por cuadrados anidados que se arman con píxeles sueltos. */
    const drawTunnel = (c: CanvasRenderingContext2D, t: number) => {
      const q = easeInOut((t - TUNNEL_MS) / (TUNNEL_END_MS - TUNNEL_MS))
      const cam = q * TUNNEL_SQUARES * TUNNEL_GAP
      const S = frame.w
      const cxm = frame.x + S / 2
      const cym = frame.y + S / 2
      const NEAR = 0.1
      const FORM_FAR = 1 + TUNNEL_GAP * 1.8
      const FORM_NEAR = 1 + TUNNEL_GAP * 0.35
      const FAR = 1 + TUNNEL_GAP * 3
      // del más lejano al más cercano
      for (let k = TUNNEL_SQUARES; k >= 0; k--) {
        const dz = 1 + k * TUNNEL_GAP - cam
        if (dz <= NEAR || dz > FAR) continue
        const scale = 1 / dz
        const depthA = clamp01((dz - NEAR) / 0.3) * clamp01((FAR - dz) / 0.8)
        const form = k === 0 ? 1 : smooth((FORM_FAR - dz) / (FORM_FAR - FORM_NEAR))
        const s = S * scale
        // contorno cuando ya está armado
        const sa = depthA * smooth((form - 0.6) / 0.4)
        strokeSquare(c, pal, cxm - s / 2, cym - s / 2, s, dpr, 0.25, sa)
        if (k === 0) continue
        // píxeles que llegan desde afuera y se apagan cuando el contorno toma su lugar
        const pa = depthA * (1 - smooth((form - 0.75) / 0.25)) * clamp01(form * 4 + 0.15)
        if (pa <= 0) continue
        const size = Math.max(1, Math.round(cell * 0.8 * scale))
        const half = size / 2
        const spread = (1 - form) ** 2
        c.save()
        c.globalCompositeOperation = 'lighter'
        c.globalAlpha = pa
        for (const tone of [0, 1] as const) {
          c.fillStyle = tone === 0 ? pal.accent : pal.fg
          for (const p of tunnel[k - 1]) {
            if (p.c !== tone) continue
            const x = cxm + (p.ux + p.ox * spread) * s
            const y = cym + (p.uy + p.oy * spread) * s
            c.fillRect(Math.round(x - half), Math.round(y - half), size, size)
          }
        }
        c.restore()
      }
    }

    /** Fases 4 y 6: el cuadrado que late; al final, barrido con corte de señal y puerta. */
    const drawFrame = (c: CanvasRenderingContext2D, t: number) => {
      if (t >= TUNNEL_MS && t < TUNNEL_END_MS) return
      const appear = smooth((t - GATHER_MS - GATHER_DUR * 0.7) / 300)
      if (appear <= 0) return
      // un latido antes del túnel
      const pp = clamp01((t - PULSE_MS) / (TUNNEL_MS - PULSE_MS))
      const beat = t >= PULSE_MS && t < TUNNEL_MS ? Math.sin(pp * Math.PI) ** 2 : 0
      const open = clamp01((t - OPEN_MS) / (LOGIN_INTRO_MS - OPEN_MS))
      const zoom = 1 + easeIn(open) * Math.max(w / frame.w, h / frame.h) * 1.6
      const fw = frame.w * zoom
      const fh = frame.h * zoom
      const fx = frame.x + frame.w / 2 - fw / 2
      const fy = frame.y + frame.h / 2 - fh / 2
      if (open > 0) {
        // la app se ve por el hueco: afuera del cuadrado, negro; adentro, dos hojas que giran
        c.save()
        c.clearRect(0, 0, w, h)
        c.fillStyle = pal.bg
        c.fillRect(0, 0, w, fy)
        c.fillRect(0, fy + fh, w, h - fy - fh)
        c.fillRect(0, fy, fx, fh)
        c.fillRect(fx + fw, fy, w - fx - fw, fh)
        const leaf = (fw / 2) * Math.cos((easeOut(open * 1.25) * Math.PI) / 2)
        if (leaf > 0.5) {
          c.fillRect(fx, fy, leaf, fh)
          c.fillRect(fx + fw - leaf, fy, leaf, fh)
          c.strokeStyle = pal.accent
          c.globalAlpha = 0.6 * (1 - open)
          c.lineWidth = 2 * dpr
          c.beginPath()
          c.moveTo(fx + leaf, fy)
          c.lineTo(fx + leaf, fy + fh)
          c.moveTo(fx + fw - leaf, fy)
          c.lineTo(fx + fw - leaf, fy + fh)
          c.stroke()
        }
        c.restore()
      }
      // barrido con corte de señal, sobre el último cuadrado del túnel
      if (t >= TUNNEL_END_MS && t < OPEN_MS) {
        const q = (t - TUNNEL_END_MS) / (OPEN_MS - TUNNEL_END_MS)
        const glitch = (q > 0.28 && q < 0.36) || (q > 0.62 && q < 0.68)
        c.save()
        if (glitch) {
          // el contorno se desdobla un instante y unas franjas se corren
          const off = Math.round((3 + 5 * hash(Math.floor(t / 33))) * dpr)
          c.globalCompositeOperation = 'lighter'
          c.lineWidth = Math.max(1, Math.round(1.5 * dpr))
          c.globalAlpha = 0.7
          c.strokeStyle = pal.soft
          c.strokeRect(fx - off, fy, fw, fh)
          c.strokeStyle = pal.fg
          c.globalAlpha = 0.35
          c.strokeRect(fx + off, fy, fw, fh)
          c.fillStyle = pal.accent
          c.globalAlpha = 0.18
          const bar = Math.max(1, Math.round(2 * dpr))
          for (let i = 0; i < 3; i++) {
            const sy = Math.round(fy + fh * hash(Math.floor(t / 50) + i * 13))
            c.fillRect(fx + off * (i - 1) * 2, sy, fw, bar)
          }
          c.globalCompositeOperation = 'source-over'
        }
        // una línea recorre el cuadrado de arriba abajo
        const ly = Math.round(fy + fh * easeInOut(q))
        c.globalAlpha = 0.07
        c.fillStyle = pal.accent
        c.fillRect(fx, fy, fw, ly - fy)
        c.globalAlpha = 0.9 * (1 - smooth((q - 0.85) / 0.15))
        c.shadowColor = pal.accent
        c.shadowBlur = 12 * dpr
        c.fillRect(fx, ly, fw, Math.max(1, Math.round(1.5 * dpr)))
        c.restore()
      }
      strokeSquare(c, pal, fx, fy, fw, dpr, beat, appear * (1 - smooth((open - 0.55) / 0.45)))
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
            const raw = sampleTerminal(work, L, pal, cell, DISSOLVE_MS)
            bits = assignTargets(raw.concat(candles), frame, cell)
          }
          if (t >= DISSOLVE_MS && t < TUNNEL_MS) {
            drawBits(ctx, t)
            drawCaption(ctx, t)
          }
          if (t >= TUNNEL_MS && t < TUNNEL_END_MS) drawTunnel(ctx, t)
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
    // Esc o cualquier tecla la saltea (la escucha es de la ventana: el foco puede estar en cualquier lado)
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
      className="fixed inset-0 z-[100] cursor-pointer bg-black select-none"
    >
      <canvas ref={canvasRef} className="absolute inset-0 block h-full w-full" />
      <p
        ref={hintRef}
        className="pointer-events-none absolute inset-x-4 bottom-[max(1.5rem,env(safe-area-inset-bottom))] text-center font-mono text-xs text-muted-foreground opacity-0"
      >
        Tocá o presioná una tecla para saltar (Esc)
      </p>
    </div>
  )
}

export default LoginIntro
