/**
 * «Paso a paso» de una lección (#887): una animación con velas de ejemplo que muestra cómo se
 * dibuja o se marca algo (un alto, un nivel, una zona) y por qué hay que esperar. Los guiones
 * viven en `lib/academy-scenes.ts` y son ilustraciones con los números de la lección: acá no se
 * calcula nada de trading (CLAUDE.md §1), solo se dibuja el guion.
 *
 * Controles: anterior, reproducir o pausar y siguiente; con varias escenas, un selector. El texto
 * de cada paso se anuncia (`aria-live`). Con `prefers-reduced-motion` los pasos cambian sin
 * transiciones y no avanza solo hasta que se aprieta «Reproducir».
 */
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import { useEffect, useState } from 'react'

import { Segmented } from '@/components/ui/segmented'
import type { Scene, SceneMark, Tone } from '@/lib/academy-scenes'
import { cn } from '@/lib/utils'

const W = 480
const H = 260
const PAD = { top: 44, right: 58, bottom: 56, left: 10 }
/** Pausa entre pasos al reproducir: alcanza para leer dos frases. */
export const STEP_MS = 4200

const TONE: Record<Tone, string> = {
  candidate: 'text-[var(--info)]',
  confirmed: 'text-primary',
  cancelled: 'text-muted-foreground',
  user: 'text-[var(--chart-accent)]',
  info: 'text-muted-foreground',
}

type Frame = {
  x: (bar: number) => number
  y: (price: number) => number
  slot: number
  /** alto de la barra de volumen (solo si la escena trae volumen) */
  vh: ((v: number) => number) | null
}

/** Alto del panel de volumen, debajo de las velas. */
const VOL_H = 46

function frameOf(scene: Scene): Frame {
  const prices = scene.candles.flatMap((c) => [c.h, c.l])
  for (const s of scene.steps)
    for (const m of s.marks) {
      if (m.kind === 'hline') prices.push(m.price)
      if (m.kind === 'zone') prices.push(m.lo, m.hi)
      if (m.kind === 'segment') prices.push(m.a[1], m.b[1])
      if (m.kind === 'profile') for (const b of m.bins) prices.push(b.lo, b.hi)
      if (m.kind === 'bubble') prices.push(m.price)
    }
  const hi = Math.max(...prices)
  const lo = Math.min(...prices)
  const span = hi - lo || 1
  const plotW = W - PAD.left - PAD.right
  const vmax = Math.max(0, ...scene.candles.map((c) => c.v ?? 0))
  const plotH = H - PAD.top - PAD.bottom - (vmax > 0 ? VOL_H + 8 : 0)
  const slot = plotW / scene.candles.length
  return {
    slot,
    x: (bar) => PAD.left + slot * (bar - 0.5),
    y: (p) => PAD.top + ((hi - p) / span) * plotH,
    vh: vmax > 0 ? (v) => (v / vmax) * VOL_H : null,
  }
}

export function LessonWalkthrough({ scenes }: { scenes: readonly Scene[] }) {
  const [sceneId, setSceneId] = useState(scenes[0]?.id ?? '')
  const scene = scenes.find((s) => s.id === sceneId) ?? scenes[0]
  if (!scene) return null
  return (
    <div className="grid min-w-0 gap-2">
      {scenes.length > 1 && (
        <div className="overflow-x-auto">
          <Segmented
            label="Escena"
            options={scenes.map((s) => s.id)}
            value={scene.id}
            format={(id) => scenes.find((s) => s.id === id)?.title ?? id}
            onChange={setSceneId}
          />
        </div>
      )}
      <ScenePlayer key={scene.id} scene={scene} />
    </div>
  )
}

function ScenePlayer({ scene }: { scene: Scene }) {
  const reduced = useReducedMotion() ?? false
  const [i, setI] = useState(0)
  const [playing, setPlaying] = useState(false)
  const last = scene.steps.length - 1
  const step = scene.steps[Math.min(i, last)]!

  // al llegar al último paso deja de reproducir solo (sin estado extra)
  const running = playing && i < last
  useEffect(() => {
    if (!running) return
    const t = window.setTimeout(() => setI((n) => Math.min(n + 1, last)), STEP_MS)
    return () => window.clearTimeout(t)
  }, [running, i, last])

  const f = frameOf(scene)
  // con muchas velas, los números de las impares y los de las velas que marca el paso
  const named = new Set(
    step.marks.flatMap((m) =>
      m.kind === 'ring' || m.kind === 'tag' || m.kind === 'cursor' || m.kind === 'bubble'
        ? [m.bar]
        : [],
    ),
  )
  const dur = reduced ? 0 : 0.35
  const button =
    'min-h-9 rounded-sm border border-border px-3 text-[12.5px] font-bold disabled:opacity-40'

  return (
    <figure className="grid min-w-0 gap-2" aria-label={`Animación: ${scene.title}`}>
      <svg
        viewBox={`0 0 ${W} ${H}`}
        role="img"
        aria-label={`${scene.title}, paso ${i + 1} de ${last + 1}: ${step.caption}`}
        className="h-auto w-full max-w-[600px] rounded-section border border-border bg-surface"
      >
        {scene.candles.map((c, k) => {
          const bar = k + 1
          if (bar > step.show) return null
          const x = f.x(bar)
          const up = c.c >= c.o
          const body = Math.max(f.slot * 0.5, 4)
          const top = f.y(Math.max(c.o, c.c))
          const h = Math.max(f.y(Math.min(c.o, c.c)) - top, 1.5)
          return (
            <motion.g
              key={bar}
              data-bar={bar}
              initial={reduced ? false : { opacity: 0, y: -8 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: dur }}
              className={up ? 'text-up' : 'text-down'}
            >
              <line x1={x} x2={x} y1={f.y(c.h)} y2={f.y(c.l)} stroke="currentColor" />
              <rect x={x - body / 2} y={top} width={body} height={h} fill="currentColor" rx={1} />
              {f.vh && c.v !== undefined && (
                <rect
                  data-volume={bar}
                  x={x - body / 2}
                  y={H - PAD.bottom - f.vh(c.v)}
                  width={body}
                  height={f.vh(c.v)}
                  fill="currentColor"
                  fillOpacity={0.45}
                />
              )}
              {(scene.candles.length <= 14 || bar % 2 === 1 || named.has(bar)) && (
                <text
                  x={x}
                  y={H - 8}
                  textAnchor="middle"
                  className="fill-muted-foreground font-mono text-[13px]"
                >
                  {bar}
                </text>
              )}
            </motion.g>
          )
        })}
        <AnimatePresence>
          {step.marks.map((m) => (
            <motion.g
              key={`${m.kind}-${JSON.stringify(m)}`}
              initial={reduced ? false : { opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={reduced ? undefined : { opacity: 0 }}
              transition={{ duration: dur }}
            >
              <Mark m={m} f={f} scene={scene} reduced={reduced} />
            </motion.g>
          ))}
        </AnimatePresence>
      </svg>
      <figcaption
        aria-live="polite"
        className="min-h-[3.2em] max-w-[68ch] text-[13.5px] leading-relaxed"
      >
        <span className="mr-2 font-mono text-[12px] text-muted-foreground">
          {i + 1}/{last + 1}
        </span>
        {step.caption}
      </figcaption>
      <div role="group" aria-label="Controles de la animación" className="flex flex-wrap gap-2">
        <button
          type="button"
          className={button}
          disabled={i === 0}
          onClick={() => {
            setPlaying(false)
            setI((n) => Math.max(n - 1, 0))
          }}
        >
          Anterior
        </button>
        <button
          type="button"
          aria-pressed={running}
          className={cn(button, 'bg-primary text-primary-foreground')}
          onClick={() => {
            if (running) return setPlaying(false)
            if (i >= last) setI(0)
            setPlaying(true)
          }}
        >
          {running ? 'Pausa' : i >= last ? 'Ver de nuevo' : 'Reproducir'}
        </button>
        <button
          type="button"
          className={button}
          disabled={i >= last}
          onClick={() => {
            setPlaying(false)
            setI((n) => Math.min(n + 1, last))
          }}
        >
          Siguiente
        </button>
      </div>
    </figure>
  )
}

function Mark({
  m,
  f,
  scene,
  reduced,
}: {
  m: SceneMark
  f: Frame
  scene: Scene
  reduced: boolean
}) {
  const draw = reduced
    ? {}
    : { initial: { pathLength: 0 }, animate: { pathLength: 1 }, transition: { duration: 0.5 } }
  const label = 'font-sans text-[14px] font-bold'
  switch (m.kind) {
    case 'ring': {
      const c = scene.candles[m.bar - 1]
      if (!c) return null
      const r = Math.max(f.slot * 0.42, 10)
      return (
        <rect
          data-mark="ring"
          className={TONE[m.tone]}
          x={f.x(m.bar) - r}
          y={f.y(c.h) - 6}
          width={r * 2}
          height={f.y(c.l) - f.y(c.h) + 12}
          rx={6}
          fill="none"
          stroke="currentColor"
          strokeWidth={2}
          strokeDasharray={m.tone === 'candidate' || m.tone === 'cancelled' ? '4 3' : undefined}
        />
      )
    }
    case 'tag': {
      const c = scene.candles[m.bar - 1]
      if (!c) return null
      const y = m.at === 'high' ? f.y(c.h) - 14 : f.y(c.l) + 24
      return (
        <text
          data-mark="tag"
          x={f.x(m.bar)}
          y={y}
          textAnchor="middle"
          fill="currentColor"
          className={cn(label, TONE[m.tone], m.tone === 'cancelled' && 'line-through')}
        >
          {m.text}
        </text>
      )
    }
    case 'hline': {
      const x1 = m.from ? f.x(m.from) : PAD.left
      const x2 = m.to ? f.x(m.to) : W - PAD.right
      const y = f.y(m.price)
      return (
        <g data-mark="hline" className={TONE[m.tone]}>
          <motion.line
            x1={x1}
            x2={x2}
            y1={y}
            y2={y}
            stroke="currentColor"
            strokeWidth={1.5}
            strokeDasharray={m.tone === 'candidate' ? '5 4' : undefined}
            {...draw}
          />
          {m.text && (
            <text x={x2 + 6} y={y + 4} fill="currentColor" className={cn(label, 'font-mono')}>
              {m.text}
            </text>
          )}
        </g>
      )
    }
    case 'segment': {
      const [ab, ap] = m.a
      const [bb, bp] = m.b
      return (
        <g data-mark="segment" className={TONE[m.tone]}>
          <motion.line
            x1={f.x(ab)}
            y1={f.y(ap)}
            x2={f.x(bb)}
            y2={f.y(bp)}
            stroke="currentColor"
            strokeWidth={1.5}
            {...draw}
          />
          {m.text && (
            <text x={f.x(bb) + 6} y={f.y(bp) - 6} fill="currentColor" className={label}>
              {m.text}
            </text>
          )}
        </g>
      )
    }
    case 'zone': {
      const x1 = f.x(m.from) - f.slot / 2
      const x2 = f.x(m.to) + f.slot / 2
      return (
        <g data-mark="zone" className={TONE[m.tone]}>
          <rect
            x={x1}
            y={f.y(m.hi)}
            width={x2 - x1}
            height={Math.max(f.y(m.lo) - f.y(m.hi), 2)}
            fill="currentColor"
            fillOpacity={0.12}
            stroke="currentColor"
            strokeDasharray="4 3"
          />
          {m.text && (
            <text x={x1 + 4} y={f.y(m.hi) - 5} fill="currentColor" className={label}>
              {m.text}
            </text>
          )}
        </g>
      )
    }
    case 'brace': {
      const x1 = f.x(m.from) - f.slot * 0.4
      const x2 = f.x(m.to) + f.slot * 0.4
      const y = H - PAD.bottom + 12
      return (
        <g data-mark="brace" className={TONE[m.tone]}>
          <path
            d={`M${x1} ${y - 5} V${y} H${x2} V${y - 5}`}
            fill="none"
            stroke="currentColor"
            strokeWidth={1.5}
          />
          <text
            x={(x1 + x2) / 2}
            y={y + 15}
            textAnchor="middle"
            fill="currentColor"
            className={label}
          >
            {m.text}
          </text>
        </g>
      )
    }
    case 'profile': {
      const vmax = Math.max(1, ...m.bins.map((b) => b.v))
      const width = (W - PAD.left - PAD.right) * 0.45
      return (
        <g data-mark="profile">
          {m.bins.map((b) => (
            <g key={b.lo} className={TONE[b.tone]}>
              <motion.rect
                x={PAD.left}
                y={f.y(b.hi) + 0.5}
                height={Math.max(f.y(b.lo) - f.y(b.hi) - 1, 1)}
                fill="currentColor"
                fillOpacity={b.tone === 'info' ? 0.25 : 0.5}
                initial={reduced ? false : { width: 0 }}
                animate={{ width: (b.v / vmax) * width }}
                transition={{ duration: reduced ? 0 : 0.5 }}
              />
            </g>
          ))}
        </g>
      )
    }
    case 'bubble': {
      // área proporcional a los contratos (radio ∝ √tamaño); solo dibuja el guion
      const r = Math.min(4 + Math.sqrt(m.size) * 1.6, 22)
      return (
        <g data-mark="bubble" className={TONE[m.tone]}>
          <circle
            cx={f.x(m.bar)}
            cy={f.y(m.price)}
            r={r}
            fill="currentColor"
            fillOpacity={0.25}
            stroke="currentColor"
            strokeWidth={1.5}
          />
          {m.text && (
            <text
              x={f.x(m.bar)}
              y={f.y(m.price) - r - 4}
              textAnchor="middle"
              fill="currentColor"
              className={cn(label, 'font-mono')}
            >
              {m.text}
            </text>
          )}
        </g>
      )
    }
    case 'cursor': {
      const x = f.x(m.bar) + f.slot / 2
      return (
        <g data-mark="cursor" className="text-muted-foreground">
          <line
            x1={x}
            x2={x}
            y1={PAD.top - 40}
            y2={H - PAD.bottom}
            stroke="currentColor"
            strokeDasharray="2 3"
          />
          <text
            x={x - 4}
            y={PAD.top - 28}
            textAnchor="end"
            fill="currentColor"
            className="font-sans text-[13px]"
          >
            {m.text ?? 'ahora'}
          </text>
        </g>
      )
    }
  }
}
