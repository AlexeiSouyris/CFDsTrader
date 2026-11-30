/**
 * Lección 11.7 (#967): ejercicio de replay «nivel = dónde, flujo = qué» sobre un día real de los
 * futuros (sorteado solo del período de investigación, `academy_session_flow.v1`). Se avanza vela
 * por vela o hasta el próximo toque; en cada toque se elige qué nivel tocó y qué dice el flujo
 * estimado, y después se muestra la respuesta del motor. La UI no detecta nada: los toques, el
 * agotamiento y la divergencia los marca `cfds_liquidity::session_flow`, y acá solo se comparan con
 * lo elegido. Es práctica: no se guarda ni da nota.
 */
import { RefreshCw } from 'lucide-react'
import { useState } from 'react'

import { Segmented } from '@/components/ui/segmented'
import { decimal } from '@/lib/format'
import {
  LEVEL_NAME,
  levelsAt,
  type FlowBar,
  type LevelKind,
  type SessionFlowDay,
} from '@/lib/widget-session-flow-api'
import { cn } from '@/lib/utils'

import { EngineStatus, Footnote } from './parts'
import { btn, openIndex, useSessionDay } from './session-day'
import { SessionChart } from './session-levels'

type Flow = 'sellers' | 'buyers' | 'none'
type Div = 'bearish' | 'bullish' | 'none'

const FLOW_TEXT: Record<Flow, string> = {
  sellers: 'Agotamiento de vendedores',
  buyers: 'Agotamiento de compradores',
  none: 'Ningún agotamiento',
}
const DIV_TEXT: Record<Div, string> = {
  bearish: 'Divergencia bajista',
  bullish: 'Divergencia alcista',
  none: 'Ninguna divergencia',
}

export function LevelFlowExercise() {
  const { state, pick, redraw } = useSessionDay()
  return (
    <div className="grid gap-3" data-widget="level-flow">
      {state.status === 'ok' ? (
        <Exercise key={`${state.data.instrument_id}|${state.data.seed}`} d={state.data} pick={pick}>
          <button type="button" className={btn} onClick={redraw}>
            <RefreshCw aria-hidden="true" className="size-3.5" />
            Otro día
          </button>
        </Exercise>
      ) : (
        <EngineStatus state={state} idle="Pidiendo un día al motor…" />
      )}
      <Footnote>
        Velas cerradas de 15 m de los futuros de un día del período de investigación. El delta es
        ESTIMADO desde cada vela (no hay lado del agresor). Toque, agotamiento y divergencia con las
        definiciones de la lección, calculados por el motor. Práctica: no se guarda ni da nota. No
        son señales.
      </Footnote>
    </div>
  )
}

/** El siguiente índice con un toque marcado por el motor, después de `from`. */
const nextTouch = (flow: FlowBar[], from: number) =>
  flow.findIndex((b, i) => i > from && b.touched.length > 0)

function Exercise({
  d,
  pick,
  children,
}: {
  d: SessionFlowDay
  pick: (id: string) => void
  children: React.ReactNode
}) {
  const start = openIndex(d)
  const n = d.candles.length
  const [cursor, setCursor] = useState(start)
  const [level, setLevel] = useState<LevelKind | null>(null)
  const [flow, setFlow] = useState<Flow | null>(null)
  const [div, setDiv] = useState<Div | null>(null)
  const [score, setScore] = useState({ right: 0, asked: 0 })
  const [revealed, setRevealed] = useState(false)
  const go = (i: number) => {
    setCursor(i)
    setLevel(null)
    setFlow(null)
    setDiv(null)
    setRevealed(false)
  }
  const bar = d.flow[cursor]
  const touch = (bar?.touched.length ?? 0) > 0
  // los niveles que ya existían al empezar la vela (los que puede tocar, como en el motor)
  const begin = Date.parse(d.candles[cursor]?.start ?? '')
  const existing = d.levels.filter((l) => Date.parse(l.exists_from) <= begin)
  const done = touch && level !== null && flow !== null && div !== null
  const next = nextTouch(d.flow, cursor)
  const answer = () => {
    if (!bar || level === null || flow === null || div === null) return
    const ok = [
      bar.touched.includes(level),
      (bar.exhaustion ?? 'none') === flow,
      (bar.divergence ?? 'none') === div,
    ]
    setScore((s) => ({ right: s.right + ok.filter(Boolean).length, asked: s.asked + 3 }))
    setRevealed(true)
  }
  const k = d.params.exhaustion_bars
  const recent = d.flow.slice(Math.max(0, cursor - k + 1), cursor + 1)
  return (
    <div className="grid gap-2.5">
      <div className="flex flex-wrap items-end gap-2">
        <Segmented
          label="Instrumento"
          options={d.instruments}
          value={d.instrument_id}
          onChange={pick}
        />
        <button
          type="button"
          className={btn}
          disabled={cursor >= n - 1}
          onClick={() => go(cursor + 1)}
        >
          Vela siguiente
        </button>
        <button type="button" className={btn} disabled={next < 0} onClick={() => go(next)}>
          Próximo toque
        </button>
        {children}
      </div>
      <SessionChart
        d={d}
        cursor={cursor}
        levels={levelsAt(d, cursor)}
        marks={touch ? [{ index: cursor, tone: 'text-[var(--info)]' }] : []}
      />
      <p aria-live="polite" className="text-[12.5px] tabular-nums">
        {`Cerró la vela de ${d.candles[cursor]?.start.slice(11, 16) ?? ''} UTC. `}
        {touch
          ? 'Esta vela tocó un nivel: respondé las tres preguntas.'
          : next < 0
            ? 'No hay más toques en este día.'
            : 'Esta vela no tocó ningún nivel.'}
        {score.asked > 0 && ` Aciertos: ${score.right} de ${score.asked}.`}
      </p>
      {touch && (
        <div className="grid gap-2" data-testid="level-flow-questions">
          <Question
            label="1. ¿Qué nivel tocó?"
            options={existing.map((l) => l.kind)}
            text={(k) => `${LEVEL_NAME[k]} (${decimal(existing.find((l) => l.kind === k)!.price)})`}
            value={level}
            onChange={setLevel}
            locked={revealed}
          />
          <Question
            label="2. ¿Qué dice el flujo estimado en esta vela?"
            options={['sellers', 'buyers', 'none'] as Flow[]}
            text={(f) => FLOW_TEXT[f]}
            value={flow}
            onChange={setFlow}
            locked={revealed}
          />
          <Question
            label="3. ¿Se confirmó una divergencia en esta vela?"
            options={['bearish', 'bullish', 'none'] as Div[]}
            text={(v) => DIV_TEXT[v]}
            value={div}
            onChange={setDiv}
            locked={revealed}
          />
          {revealed && bar ? (
            <Reveal bar={bar} recent={recent} />
          ) : (
            <button
              type="button"
              className={cn(btn, 'justify-self-start')}
              disabled={!done}
              onClick={answer}
            >
              Ver la respuesta del motor
            </button>
          )}
        </div>
      )}
    </div>
  )
}

function Question<T extends string>({
  label,
  options,
  text,
  value,
  onChange,
  locked,
}: {
  label: string
  options: T[]
  text: (v: T) => string
  value: T | null
  onChange: (v: T) => void
  locked: boolean
}) {
  return (
    <fieldset className="grid gap-1" disabled={locked}>
      <legend className="text-[12.5px] font-semibold">{label}</legend>
      <div className="flex flex-wrap gap-1.5">
        {options.map((o) => (
          <button
            key={o}
            type="button"
            aria-pressed={value === o}
            onClick={() => onChange(o)}
            className={cn(btn, value === o && 'bg-primary text-primary-foreground')}
          >
            {text(o)}
          </button>
        ))}
      </div>
    </fieldset>
  )
}

function Reveal({ bar, recent }: { bar: FlowBar; recent: FlowBar[] }) {
  return (
    <div role="status" className="grid gap-0.5 text-[12.5px]" data-testid="level-flow-answer">
      <p>
        Nivel tocado: {bar.touched.map((k) => LEVEL_NAME[k]).join(', ')}. Flujo:{' '}
        {FLOW_TEXT[bar.exhaustion ?? 'none']}. {DIV_TEXT[bar.divergence ?? 'none']}.
      </p>
      <p className="tabular-nums text-muted-foreground">
        Delta estimado de las últimas velas (motor):{' '}
        {recent.map((b) => (b.est_delta === null ? '—' : decimal(b.est_delta))).join(' · ')}
      </p>
    </div>
  )
}
