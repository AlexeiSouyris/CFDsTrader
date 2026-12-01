/**
 * Lección 11.8 (#1089): el checklist del fade de la desviación VWAP, paso a paso y animado:
 * Régimen → Ubicación → Confirmación → Objetivo. **Es un dibujo, no un cálculo** (CLAUDE.md §1):
 * las velas, el VWAP y las bandas son números redondos de ejemplo puestos a mano, rotulados así.
 * El VWAP real lo calcula el motor (capa «VWAP de sesión y bandas»). Cada paso dice qué dato hace
 * falta y lleva a su lección (11.3 la gamma, 11.4 la absorción).
 */
import { ArrowRight, ChevronLeft, ChevronRight, Pause, Play } from 'lucide-react'
import { useEffect, useState } from 'react'

import { focusLesson } from '@/lib/academy-locks'
import { cn } from '@/lib/utils'

import { Footnote } from './parts'

type Step = {
  id: 'regimen' | 'ubicacion' | 'confirmacion' | 'objetivo'
  name: string
  question: string
  data: string
  have: 'sí' | 'en parte' | 'no'
  lesson?: { id: string; title: string }
}

const STEPS: Step[] = [
  {
    id: 'regimen',
    name: 'Régimen',
    question: '¿Los dealers están largos en gamma? Su cobertura iría en contra del movimiento.',
    data: 'Hace falta una estimación de la GEX del día. No la tenemos.',
    have: 'no',
    lesson: { id: '11.3', title: 'GEX (exposición gamma)' },
  },
  {
    id: 'ubicacion',
    name: 'Ubicación',
    question: '¿El precio llegó a la banda de 2σ o más y además está sobre un nivel?',
    data: 'El VWAP y sus bandas los calcula el motor; los niveles de sesión, también. Los de gamma, no.',
    have: 'en parte',
    lesson: { id: '11.5', title: 'Niveles de sesión' },
  },
  {
    id: 'confirmacion',
    name: 'Confirmación',
    question: '¿Hubo absorción en el extremo y después agresión del lado contrario?',
    data: 'Hacen falta los trades uno por uno. Con velas solo hay una aproximación.',
    have: 'en parte',
    lesson: { id: '11.4', title: 'Absorción' },
  },
  {
    id: 'objetivo',
    name: 'Objetivo',
    question: 'Objetivo: el VWAP. Stop: más allá del extremo de la absorción.',
    data: 'El VWAP se mueve: el objetivo se revisa vela a vela, siempre con velas cerradas.',
    have: 'sí',
  },
]

/** Velas del dibujo, en unidades del dibujo (no son precios). */
const CANDLES = [
  [50, 53, 48, 52],
  [52, 55, 51, 54],
  [54, 58, 53, 57],
  [57, 61, 56, 60],
  [60, 66, 59, 65],
  [65, 71, 64, 69],
  [69, 76, 68, 70],
  [70, 72, 64, 65],
  [65, 66, 58, 59],
  [59, 61, 54, 56],
] as const
/** VWAP y σ del dibujo en cada vela (puestos a mano). */
const VWAP = [51, 52, 53.5, 55, 57, 59, 61, 62, 62, 61.5]
const SD = [2, 2.4, 3, 3.5, 4, 4.5, 5, 5.2, 5.2, 5.2]
/** La vela del ejemplo que llega a +2σ sobre el nivel, y el nivel. */
const SETUP = 6
const LEVEL = 74

const W = 320
const H = 170
const X0 = 16
const SLOT = 28
const yOf = (v: number) => H - 12 - (v - 40) * 3.4
const xOf = (i: number) => X0 + i * SLOT + SLOT / 2

function line(values: number[]) {
  return values.map((v, i) => `${xOf(i)},${yOf(v)}`).join(' ')
}

const DWELL_MS = 4200

export function VwapFadeStepper() {
  const [at, setAt] = useState(0)
  const reduced =
    typeof window !== 'undefined' &&
    window.matchMedia?.('(prefers-reduced-motion: reduce)').matches === true
  const [playing, setPlaying] = useState(!reduced)
  useEffect(() => {
    if (!playing) return
    const t = window.setTimeout(() => setAt((i) => (i + 1) % STEPS.length), DWELL_MS)
    return () => window.clearTimeout(t)
  }, [playing, at])
  const go = (i: number) => {
    setPlaying(false)
    setAt(i)
  }
  const step = STEPS[at]
  const on = (id: Step['id']) => STEPS.findIndex((s) => s.id === id) <= at
  const nav =
    'inline-flex min-h-9 items-center gap-1 rounded-sm border border-border px-2.5 text-[12px] font-semibold hover:bg-surface disabled:opacity-40 sm:min-h-8'
  return (
    <div data-widget="vwap-fade" className="grid gap-2">
      <ol aria-label="Pasos del checklist" className="grid grid-cols-4 gap-1">
        {STEPS.map((s, i) => (
          <li key={s.id} className="min-w-0">
            <button
              type="button"
              aria-current={i === at ? 'step' : undefined}
              onClick={() => go(i)}
              className={cn(
                'relative grid w-full min-w-0 gap-1 overflow-hidden rounded-sm border px-1.5 py-1 text-left text-[11.5px] font-semibold transition-colors',
                i === at ? 'border-ring text-foreground' : 'border-border text-muted-foreground',
              )}
            >
              <span className="truncate">
                <span className="font-mono">{i + 1}</span> {s.name}
              </span>
              <span aria-hidden="true" className="block h-0.5 w-full bg-border">
                <span
                  key={`${at}-${playing}`}
                  className={cn(
                    'block h-full bg-[var(--chart-vwap)]',
                    i < at && 'w-full',
                    i > at && 'w-0',
                    i === at && (playing ? 'vwap-step-fill' : 'w-full'),
                  )}
                  style={i === at && playing ? { animationDuration: `${DWELL_MS}ms` } : undefined}
                />
              </span>
            </button>
          </li>
        ))}
      </ol>

      <figure className="panel m-0 grid gap-1 rounded-section px-2 py-2">
        <svg
          viewBox={`0 0 ${W} ${H}`}
          role="img"
          aria-label={`Dibujo de ejemplo del paso ${at + 1}, ${step.name}: velas, VWAP y bandas puestos a mano`}
          className="h-auto w-full max-w-[520px]"
        >
          {[3, 2, 1].map((k) => (
            <g
              key={k}
              opacity={on('ubicacion') ? 0.35 + 0.15 * (3 - k) : 0.15}
              className="transition-opacity duration-500"
            >
              <polyline
                points={line(VWAP.map((v, i) => v + k * SD[i]))}
                fill="none"
                stroke="var(--chart-vwap)"
                strokeDasharray="4 3"
                strokeWidth={1}
              />
              <polyline
                points={line(VWAP.map((v, i) => v - k * SD[i]))}
                fill="none"
                stroke="var(--chart-vwap)"
                strokeDasharray="4 3"
                strokeWidth={1}
              />
            </g>
          ))}
          <polyline points={line(VWAP)} fill="none" stroke="var(--chart-vwap)" strokeWidth={1.8} />
          <text
            x={W - 4}
            y={yOf(VWAP[VWAP.length - 1]) - 3}
            textAnchor="end"
            className="fill-[var(--chart-vwap)] text-[9px]"
          >
            VWAP
          </text>
          {CANDLES.map(([o, h, l, c], i) => {
            const up = c >= o
            return (
              <g key={i}>
                <line
                  x1={xOf(i)}
                  x2={xOf(i)}
                  y1={yOf(h)}
                  y2={yOf(l)}
                  stroke="currentColor"
                  strokeOpacity={0.7}
                />
                <rect
                  x={xOf(i) - 6}
                  width={12}
                  y={yOf(Math.max(o, c))}
                  height={Math.max(1, Math.abs(yOf(o) - yOf(c)))}
                  fill={up ? 'var(--chart-up)' : 'var(--chart-down)'}
                />
              </g>
            )
          })}
          {/* régimen: el dato que falta */}
          <g opacity={at === 0 ? 1 : 0} className="transition-opacity duration-500">
            <rect
              x={X0}
              y={6}
              width={132}
              height={20}
              rx={3}
              fill="var(--background)"
              stroke="currentColor"
              strokeOpacity={0.4}
              strokeDasharray="3 2"
            />
            <text x={X0 + 6} y={20} className="fill-current text-[10px]">
              gamma de los dealers: ¿+ o −?
            </text>
          </g>
          {/* ubicación: el nivel y la vela en +2σ */}
          <g opacity={on('ubicacion') ? 1 : 0} className="transition-opacity duration-500">
            <line
              x1={X0}
              x2={W - 4}
              y1={yOf(LEVEL)}
              y2={yOf(LEVEL)}
              stroke="var(--chart-mark)"
              strokeDasharray="6 3"
            />
            <text x={X0 + 2} y={yOf(LEVEL) - 3} className="fill-[var(--chart-mark)] text-[9px]">
              nivel
            </text>
            <circle
              cx={xOf(SETUP)}
              cy={yOf(CANDLES[SETUP][1])}
              r={9}
              fill="none"
              stroke="var(--chart-mark)"
              strokeWidth={1.5}
            />
            <text
              x={xOf(SETUP) + 11}
              y={yOf(CANDLES[SETUP][1]) + 3}
              className="fill-current text-[9px]"
            >
              +2σ
            </text>
          </g>
          {/* confirmación: absorción y giro */}
          <g opacity={on('confirmacion') ? 1 : 0} className="transition-opacity duration-500">
            <rect
              x={xOf(SETUP) - 9}
              y={yOf(76.5)}
              width={18}
              height={yOf(68) - yOf(76.5)}
              fill="none"
              stroke="var(--chart-signal)"
              strokeDasharray="2 2"
            />
            <text
              x={xOf(SETUP + 1) + 8}
              y={yOf(71)}
              className="fill-[var(--chart-signal)] text-[9px]"
            >
              absorción → giro
            </text>
          </g>
          {/* objetivo: el VWAP y el stop */}
          <g opacity={on('objetivo') ? 1 : 0} className="transition-opacity duration-500">
            <line
              x1={xOf(SETUP)}
              x2={xOf(SETUP)}
              y1={yOf(70)}
              y2={yOf(VWAP[SETUP]) - 4}
              stroke="var(--chart-vwap)"
              strokeWidth={1.5}
              markerEnd="url(#vwap-fade-arrow)"
            />
            <line
              x1={xOf(SETUP) - 12}
              x2={xOf(SETUP) + 40}
              y1={yOf(78)}
              y2={yOf(78)}
              stroke="var(--chart-down)"
            />
            <text
              x={xOf(SETUP) + 42}
              y={yOf(78) + 3}
              className="fill-[var(--chart-down)] text-[9px]"
            >
              stop
            </text>
            <defs>
              <marker
                id="vwap-fade-arrow"
                viewBox="0 0 6 6"
                refX="3"
                refY="3"
                markerWidth="6"
                markerHeight="6"
                orient="auto"
              >
                <path d="M0,0 L6,3 L0,6 z" fill="var(--chart-vwap)" />
              </marker>
            </defs>
          </g>
        </svg>
        <figcaption className="text-[11px] text-muted-foreground">
          Dibujo de ejemplo, con números puestos a mano: no son datos ni cotizaciones.
        </figcaption>
      </figure>

      <section
        aria-label={`Paso ${at + 1}: ${step.name}`}
        aria-live="polite"
        className="grid min-h-28 content-start gap-1"
      >
        <p className="text-[13px] font-semibold">
          {at + 1}. {step.name}
        </p>
        <p className="max-w-[68ch] text-[12.5px] leading-relaxed">{step.question}</p>
        <p className="max-w-[68ch] text-[12px] text-muted-foreground">
          <span className="font-semibold text-foreground" data-have={step.have}>
            ¿Lo tenemos? {step.have}.
          </span>{' '}
          {step.data}
        </p>
        {step.lesson && (
          <a
            href="#academia"
            onClick={() => focusLesson(step.lesson!.id)}
            className="inline-flex items-center gap-1 justify-self-start text-[12px] font-semibold underline underline-offset-2"
          >
            Ir a la lección {step.lesson.id} · {step.lesson.title}
            <ArrowRight aria-hidden="true" className="size-3.5" />
          </a>
        )}
      </section>

      <div className="flex flex-wrap gap-2">
        <button type="button" disabled={at === 0} onClick={() => go(at - 1)} className={nav}>
          <ChevronLeft aria-hidden="true" className="size-3.5" />
          Anterior
        </button>
        <button
          type="button"
          disabled={at === STEPS.length - 1}
          onClick={() => go(at + 1)}
          className={nav}
        >
          Siguiente
          <ChevronRight aria-hidden="true" className="size-3.5" />
        </button>
        <button type="button" onClick={() => setPlaying((p) => !p)} className={nav}>
          {playing ? (
            <Pause aria-hidden="true" className="size-3.5" />
          ) : (
            <Play aria-hidden="true" className="size-3.5" />
          )}
          {playing ? 'Pausar' : 'Reproducir'}
        </button>
      </div>
      <Footnote>
        Si un paso falla, no se sigue: sin el régimen no hay setup completo. Aun con los cuatro, es
        una probabilidad, no una promesa; y no está probado como ventaja en esta app.
      </Footnote>
    </div>
  )
}
