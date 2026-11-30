/**
 * Lecciones 13.1 a 13.7 (#968): las reglas de Bruni, paso a paso, sobre **velas reales**
 * guardadas de los futuros del Nasdaq (US100, 15 m) de una fecha del **período de investigación**
 * (la sortea el motor, como el replay de los exámenes; la fecha real queda oculta). En cada vela el
 * motor dice qué condición se cumple («Lente Bruni», `bruni_lens.v1`); el widget pinta la
 * condición de la lección vela por vela y avanza solo, como una animación. La UI no calcula nada.
 *
 * Educativo: no es una señal de operar; esas reglas no pasaron nuestro método (lección 10.7).
 */
import { Pause, Play, RefreshCw } from 'lucide-react'
import { useEffect, useState } from 'react'

import { LensChecklist, LensNote } from '@/components/ui/bruni-lens-panel'
import { ReplayChart, type ChartBand, type ChartLine } from '@/components/ui/replay-chart'
import { Segmented } from '@/components/ui/segmented'
import {
  STATUS_TEXT,
  type BruniLens,
  type ConditionsC,
  type LensCandle,
  type LensStatus,
} from '@/lib/bruni-lens'
import { priceDigits } from '@/lib/format'
import { lensReplay, openReplay, stepReplay, withStep } from '@/lib/replay-api'
import type { ReplayBar } from '@/lib/replay-contracts'

import { Footnote } from './parts'

/** Qué mira la lección: una condición de la estrategia C, el setup de C o el de A. */
type Focus = keyof ConditionsC | 'setup_c' | 'setup_a' | 'profile'

const FOCUS_TEXT: Record<Focus, string> = {
  profile: 'el perfil de ayer y el de hoy',
  window: 'el horario de entrada',
  structure: 'la estructura a favor',
  displacement: 'el área de valor y el POC de hoy más allá de los de ayer',
  value_area_return: 'la vuelta al área de valor de ayer',
  structure_intact: 'el extremo de la estructura sin perforar',
  close_beyond_previous: 'el cierre más allá de la vela anterior',
  close_beyond_value_area: 'el cierre más allá del VAH (VAL en cortos) con margen',
  volume: 'el volumen «eficiente»',
  first_or_reentry: 'primera operación o reentrada',
  strong_data: 'el día sin dato fuerte',
  room: 'el recorrido hasta el extremo de la estructura',
  warmup: 'los datos suficientes',
  setup_c: 'el setup completo de la estrategia C',
  setup_a: 'el setup de la estrategia A (dos velas con cuerpo)',
}

const SIDES = ['Largos', 'Cortos'] as const
/** Pasos de la animación: uno por segundo, y como mucho un día de velas por «buscar». */
const TICK_MS = 1000
const MAX_SEARCH = 96

function statusOf(c: LensCandle, focus: Focus, side: 'long' | 'short'): LensStatus {
  if (focus === 'setup_a') return c.a.setup ? 'met' : 'not_met'
  if (focus === 'setup_c') return c.c[side].setup ? 'met' : 'not_met'
  if (focus === 'profile') return c.profile ? 'met' : 'no_data'
  return c.c[side].conditions[focus]
}

const TONE: Record<LensStatus, ChartBand['tone']> = {
  met: 'up',
  not_met: 'down',
  no_data: 'neutral',
  not_applicable: 'neutral',
}

type Session = { id: string; bars: ReplayBar[]; cursor: number; done: boolean; lens: BruniLens }

export function BruniWalkthrough({ focus }: { focus: Focus }) {
  const [s, setS] = useState<Session | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [playing, setPlaying] = useState(false)
  const [side, setSide] = useState<(typeof SIDES)[number]>('Largos')
  const sideKey = side === 'Largos' ? 'long' : 'short'

  const start = async () => {
    setBusy(true)
    setError(null)
    setPlaying(false)
    try {
      const open = await openReplay({ kind: 'bruni' })
      const lens = await lensReplay(open.session_id)
      setS({ id: open.session_id, bars: open.bars, cursor: open.cursor, done: false, lens })
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    } finally {
      setBusy(false)
    }
  }

  /** Avanza `n` velas y vuelve a pedir la lente (solo hasta el cursor). */
  const advance = async (now: Session | null, n: number): Promise<Session | null> => {
    if (!now || now.done) return now
    const st = await stepReplay(now.id, n)
    const lens = await lensReplay(now.id)
    const next = { ...now, bars: withStep(now.bars, st), cursor: st.cursor, done: st.done, lens }
    setS(next)
    return next
  }

  const run = async (task: () => Promise<unknown>) => {
    setBusy(true)
    setError(null)
    try {
      await task()
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
      setPlaying(false)
    } finally {
      setBusy(false)
    }
  }

  /** Avanza vela a vela hasta que la condición de la lección se cumpla (o un día de velas). */
  const search = () =>
    run(async () => {
      let next = s
      for (let k = 0; k < MAX_SEARCH; k++) {
        next = await advance(next, 1)
        const last = next?.lens.candles.at(-1)
        if (!next || next.done || (last && statusOf(last, focus, sideKey) === 'met')) return
      }
    })

  // la animación: una vela por paso, mientras esté en «Reproducir»
  useEffect(() => {
    if (!playing || busy || !s || s.done) return
    const t = setTimeout(() => void run(() => advance(s, 1)), TICK_MS)
    return () => clearTimeout(t)
  })

  if (!s)
    return (
      <div className="grid gap-3" data-widget="bruni-walkthrough">
        <p className="text-[13px]">
          El motor elige un día del período de investigación (US100, futuros del Nasdaq, velas de 15
          m) y te muestra, vela por vela, {FOCUS_TEXT[focus]}.
        </p>
        <button
          type="button"
          disabled={busy}
          onClick={() => void start()}
          className="min-h-9 justify-self-start rounded-sm bg-primary px-3 text-[12.5px] font-bold text-primary-foreground disabled:opacity-60"
        >
          {busy ? 'Pidiendo velas reales…' : 'Empezar con velas reales'}
        </button>
        {error && (
          <p role="alert" className="text-[12.5px] text-down">
            El motor no respondió ({error}). Sin el motor no se muestra ningún número.
          </p>
        )}
        <LensNote volume />
      </div>
    )

  const rows = new Map(s.lens.candles.map((c) => [c.index, c]))
  const candle = rows.get(s.cursor)
  const digits = priceDigits(s.bars.slice(0, 50).flatMap((b) => [b.open, b.high, b.low, b.close]))
  const bands: ChartBand[] = s.bars.flatMap((b) => {
    const c = rows.get(b.index)
    return c ? [{ index: b.index, tone: TONE[statusOf(c, focus, sideKey)] }] : []
  })
  const p = candle?.profile
  const lines: ChartLine[] = p
    ? [
        { price: p.previous.vah, label: 'VAH ayer', tone: 'mark' },
        { price: p.previous.poc, label: 'POC ayer', tone: 'mark' },
        { price: p.previous.val, label: 'VAL ayer', tone: 'mark' },
        { price: p.developing.poc, label: 'POC hoy', tone: 'order' },
      ]
    : []
  const setupSide = candle?.c[sideKey]
  if (setupSide?.setup && setupSide.stop)
    lines.push({ price: setupSide.stop, label: 'stop', tone: 'order' })
  if (setupSide?.setup && setupSide.extreme)
    lines.push({ price: setupSide.extreme, label: 'extremo', tone: 'order' })
  if (candle?.a.setup && candle.a.stop)
    lines.push({ price: candle.a.stop, label: 'stop A', tone: 'order' })
  const now = candle ? statusOf(candle, focus, sideKey) : 'no_data'
  return (
    <div className="grid gap-3" data-widget="bruni-walkthrough">
      <LensNote volume={s.lens.volume} />
      <div className="flex flex-wrap items-center gap-2">
        <Segmented
          label="Lado"
          options={[...SIDES]}
          value={side}
          onChange={(v) => setSide(v as (typeof SIDES)[number])}
        />
        <button
          type="button"
          disabled={s.done}
          onClick={() => setPlaying((x) => !x)}
          className="inline-flex min-h-9 items-center gap-1 rounded-sm border border-border px-3 text-[12.5px] font-semibold"
        >
          {playing ? (
            <Pause aria-hidden className="size-3.5" />
          ) : (
            <Play aria-hidden className="size-3.5" />
          )}
          {playing ? 'Pausa' : 'Reproducir'}
        </button>
        <button
          type="button"
          disabled={busy || s.done}
          onClick={() => void run(() => advance(s, 1))}
          className="min-h-9 rounded-sm border border-border px-3 text-[12.5px] font-semibold"
        >
          Una vela
        </button>
        <button
          type="button"
          disabled={busy || s.done}
          onClick={() => void search()}
          className="min-h-9 rounded-sm border border-border px-3 text-[12.5px] font-semibold"
        >
          Hasta que se cumpla
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => void start()}
          className="inline-flex min-h-9 items-center gap-1 rounded-sm border border-border px-3 text-[12.5px] font-semibold"
        >
          <RefreshCw aria-hidden className="size-3.5" />
          Otro día
        </button>
      </div>
      <p role="status" className="text-[13px]">
        Vela {s.cursor + 1}: {FOCUS_TEXT[focus]} → <strong>{STATUS_TEXT[now]}</strong>
      </p>
      <ReplayChart bars={s.bars} digits={digits} bands={bands} lines={lines} height={300} />
      {candle && <LensChecklist lens={s.lens} candle={candle} />}
      {error && (
        <p role="alert" className="text-[12.5px] text-down">
          El motor no respondió ({error}).
        </p>
      )}
      <Footnote>
        Fondo verde: en esa vela se cumple {FOCUS_TEXT[focus]}; rojo: no; gris: sin datos o todavía
        no aplica. Velas reales de los futuros del Nasdaq de una fecha del período de investigación
        (la fecha queda oculta). Perfil desde las barras de 1 minuto con volumen real. Lo calcula el
        motor con las reglas congeladas del programa 4.
      </Footnote>
    </div>
  )
}

export const Bruni131 = () => <BruniWalkthrough focus="profile" />
export const Bruni132 = () => <BruniWalkthrough focus="displacement" />
export const Bruni133 = () => <BruniWalkthrough focus="value_area_return" />
export const Bruni134 = () => <BruniWalkthrough focus="close_beyond_value_area" />
export const Bruni135 = () => <BruniWalkthrough focus="volume" />
export const Bruni136 = () => <BruniWalkthrough focus="setup_c" />
export const Bruni137 = () => <BruniWalkthrough focus="setup_a" />
