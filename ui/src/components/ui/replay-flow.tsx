/**
 * Examen de replay de nivel + flujo (#981, lección 11.7). El cursor lo para el motor en cada vela
 * que él marca como toque de un nivel de sesión (`replay_session.v1#/$defs/flow`); acá se elige el
 * nivel y se juzgan agotamiento y divergencia, y se manda la respuesta
 * (`replay_flow_answer.v1`). La UI no detecta toques ni calcula el flujo: muestra lo que mandó el
 * motor, y nada dice si se acertó hasta terminar. El resultado es `exam_result.v1#/properties/flow`.
 */
import { Check, X } from 'lucide-react'
import { useState } from 'react'

import { decimal } from '@/lib/format'
import type {
  DivergenceRead,
  ExhaustionRead,
  FlowAnswer,
  FlowAnswerRequest,
  FlowGrade,
  FlowView,
} from '@/lib/replay-contracts'
import { cn } from '@/lib/utils'
import { LEVEL_NAME, type LevelKind } from '@/lib/widget-session-flow-api'

const EXHAUSTION_TEXT: Record<ExhaustionRead, string> = {
  sellers: 'Agotamiento de vendedores',
  buyers: 'Agotamiento de compradores',
  none: 'Ningún agotamiento',
}
const DIVERGENCE_TEXT: Record<DivergenceRead, string> = {
  bearish: 'Divergencia bajista',
  bullish: 'Divergencia alcista',
  none: 'Ninguna divergencia',
}

const btn =
  'min-h-9 rounded-sm border border-border px-3 text-[12.5px] font-semibold hover:border-rule hover:bg-surface disabled:opacity-60'

const delta = (d: string | null) => (d === null ? '—' : decimal(d))

function Question<T extends string>({
  label,
  options,
  text,
  value,
  onChange,
}: {
  label: string
  options: T[]
  text: (v: T) => string
  value: T | null
  onChange: (v: T) => void
}) {
  return (
    <fieldset className="grid gap-1">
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

/**
 * El panel del examen de flujo: si la vela del cursor es un toque, las tres preguntas; si no, qué
 * hacer. Siempre, el delta estimado de las últimas velas (el que mandó el motor).
 */
export function FlowPanel({
  flow,
  cursor,
  answers,
  busy,
  onAnswer,
}: {
  flow: FlowView
  cursor: number
  answers: FlowAnswer[]
  busy: boolean
  onAnswer: (req: FlowAnswerRequest) => void
}) {
  const pending = flow.pending_touch === cursor
  const k = flow.params.exhaustion_bars
  const recent = flow.bars.filter((b) => b.index > cursor - k && b.index <= cursor)
  // los niveles que ya existían al empezar la vela del cursor: los que puede haber tocado
  const existing = flow.levels.filter((l) => l.from_index <= cursor)
  return (
    <section aria-label="Toque del motor" className="grid content-start gap-2.5">
      <h3 className="text-[13px] font-bold">Nivel + flujo</h3>
      {pending ? (
        // una respuesta nueva por toque: se reinicia al cambiar de vela
        <TouchForm
          key={cursor}
          levels={existing.map((l) => l.kind)}
          price={(kind) => existing.find((l) => l.kind === kind)!.price}
          busy={busy}
          onAnswer={onAnswer}
        />
      ) : (
        <p role="status" className="text-[12.5px] text-muted-foreground">
          Avanzá: el motor para el cursor en la próxima vela que toque un nivel de sesión.
        </p>
      )}
      <p className="text-[12px] tabular-nums">
        Delta estimado de las últimas {k} velas (motor):{' '}
        <span className="font-mono">{recent.map((b) => delta(b.est_delta)).join(' · ')}</span>
        {recent.at(-1)?.cum_delta != null && (
          <>
            {' '}
            · acumulado del día <span className="font-mono">{delta(recent.at(-1)!.cum_delta)}</span>
          </>
        )}
      </p>
      <p className="text-[11.5px] text-muted-foreground">
        Respuestas dadas: {answers.length}. No se dice si acertaste hasta terminar. Toque con
        tolerancia de {decimal(flow.params.touch_tolerance_atr)} × ATR({flow.params.atr_period});
        agotamiento con {k} velas; divergencia en la vela que confirma el pivote (
        {flow.params.pivot_strength} velas). El delta es estimado desde cada vela, no es el real.
      </p>
    </section>
  )
}

function TouchForm({
  levels,
  price,
  busy,
  onAnswer,
}: {
  levels: LevelKind[]
  price: (kind: LevelKind) => string
  busy: boolean
  onAnswer: (req: FlowAnswerRequest) => void
}) {
  const [level, setLevel] = useState<LevelKind | null>(null)
  const [exhaustion, setExhaustion] = useState<ExhaustionRead | null>(null)
  const [divergence, setDivergence] = useState<DivergenceRead | null>(null)
  const ready = level !== null && exhaustion !== null && divergence !== null
  return (
    <div className="grid gap-2" data-testid="flow-touch">
      <p role="status" className="text-[12.5px] font-semibold">
        Esta vela tocó un nivel: contestá para seguir.
      </p>
      <Question
        label="1. ¿Qué nivel tocó?"
        options={levels}
        text={(k) => `${LEVEL_NAME[k]} (${decimal(price(k))})`}
        value={level}
        onChange={setLevel}
      />
      <Question
        label="2. ¿Qué dice el flujo estimado en esta vela?"
        options={['sellers', 'buyers', 'none'] as ExhaustionRead[]}
        text={(v) => EXHAUSTION_TEXT[v]}
        value={exhaustion}
        onChange={setExhaustion}
      />
      <Question
        label="3. ¿Se confirmó una divergencia en esta vela?"
        options={['bearish', 'bullish', 'none'] as DivergenceRead[]}
        text={(v) => DIVERGENCE_TEXT[v]}
        value={divergence}
        onChange={setDivergence}
      />
      <button
        type="button"
        disabled={!ready || busy}
        onClick={() => ready && onAnswer({ level, exhaustion, divergence })}
        className="min-h-9 justify-self-start rounded-sm bg-primary px-3 text-[12.5px] font-bold text-primary-foreground disabled:opacity-60"
      >
        Responder
      </button>
    </div>
  )
}

/** `exam_result.v1#/properties/flow`: cada toque del motor contra la respuesta. */
export function FlowResult({
  g,
  pct,
  barAt,
}: {
  g: FlowGrade
  pct: (p: string | null) => string
  barAt: (i: number) => string
}) {
  const ok = (v: boolean) => {
    const Icon = v ? Check : X
    return <Icon aria-label={v ? 'bien' : 'mal'} className="inline size-3.5 align-[-2px]" />
  }
  return (
    <>
      <dl className="grid grid-cols-2 gap-x-4 gap-y-1 text-[12.5px] sm:grid-cols-4">
        {[
          ['Toques del motor', String(g.touches)],
          ['Contestados', String(g.answered)],
          ['Aciertos', String(g.correct)],
          ['Nota', pct(g.score_pct)],
        ].map(([k, v]) => (
          <div key={k}>
            <dt className="text-muted-foreground">{k}</dt>
            <dd className="font-mono font-semibold">{v}</dd>
          </div>
        ))}
      </dl>
      {g.items.length > 0 && (
        <ul className="grid gap-1 text-[12px]">
          {g.items.map((t) => (
            <li key={t.bar_index} data-testid="flow-item">
              <span className="font-semibold">{barAt(t.bar_index)}</span> · motor:{' '}
              {t.touched.map((k) => LEVEL_NAME[k]).join(', ')}; {EXHAUSTION_TEXT[t.exhaustion]};{' '}
              {DIVERGENCE_TEXT[t.divergence]}.{' '}
              {t.answer ? (
                <span className="text-muted-foreground">
                  Vos: {ok(t.level_ok)} {LEVEL_NAME[t.answer.level]}, {ok(t.exhaustion_ok)}{' '}
                  {EXHAUSTION_TEXT[t.answer.exhaustion]}, {ok(t.divergence_ok)}{' '}
                  {DIVERGENCE_TEXT[t.answer.divergence]}.
                </span>
              ) : (
                <span className="text-muted-foreground">Sin respuesta: no acierta.</span>
              )}
            </li>
          ))}
        </ul>
      )}
      <p className="text-[12px] text-muted-foreground">
        Un toque acierta si el nivel está entre los que tocó la vela y agotamiento y divergencia son
        los que marca el motor, calculados con las mismas velas que viste. Es una lectura del
        pasado, no una señal.
      </p>
    </>
  )
}
