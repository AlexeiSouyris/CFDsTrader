/**
 * Replay de la Academia (#772, diseño §5): práctica vela a vela con velas del pasado, con marcas
 * de niveles y pivotes (#773), un ticket de estudio (#791) y el resultado del motor al terminar
 * (#790): primero el proceso, al final el R y recién ahí la fecha real. El motor
 * elige instrumento, timeframe y fecha (solo del período de investigación) y guarda el cursor: la
 * UI pide «avanzar N» y dibuja solo las velas que vuelven, nunca una posterior. La fecha real no
 * viaja hasta el final. La UI no calcula nada de trading.
 *
 * El examen de una lección (#826) se empieza desde la Academia y se sigue acá: al terminar, se
 * vuelve a pedir el progreso y se muestra lo que dice el motor de la lección. En el examen de nivel
 * + flujo (#981) el motor para el cursor en cada toque y el panel pide la respuesta.
 */
import { useState, type KeyboardEvent } from 'react'

import { BruniPractice, BruniResult } from '@/components/ui/replay-bruni'
import { ReplayChart } from '@/components/ui/replay-chart'
import { FlowPanel } from '@/components/ui/replay-flow'
import { VwapPanel } from '@/components/ui/replay-vwap'
import { LessonExamBanner, LessonVerdict } from '@/components/ui/replay-lesson'
import { MarkForm, SessionLog, StudyTicket, type Picked } from '@/components/ui/replay-tools'
import { ReplayResult } from '@/components/ui/replay-result'
import { Segmented } from '@/components/ui/segmented'
import { ToolLock } from '@/components/ui/tool-lock'
import { reloadAcademy } from '@/lib/academy-api'
import { LENS_INSTRUMENTS } from '@/lib/bruni-lens'
import { decimal, priceDigits } from '@/lib/format'
import { instrumentLabel, useInstrumentNames } from '@/lib/liquidity-api'
import { GatewayError } from '@/lib/paper-api'
import { cn } from '@/lib/utils'
import {
  answerFlow,
  answerVwap,
  barLabel,
  finishReplay,
  fresh,
  kept,
  keep,
  markReplay,
  openReplay,
  orderReplay,
  stepReplay,
  withFlow,
  withStep,
  withVwap,
  vwapSeries,
  type Live,
} from '@/lib/replay-api'
import type {
  FlowAnswerRequest,
  MarkRequest,
  OrderRequest,
  ReplayKind,
  SessionRequest,
  VwapAnswerRequest,
} from '@/lib/replay-contracts'
import { LEVEL_NAME } from '@/lib/widget-session-flow-api'

const STEPS = [1, 5, 20, 100] as const

const ERRORS: Record<number, string> = {
  503: 'El motor no pudo armar una sesión con velas completas ahora. Probá de nuevo.',
  404: 'La sesión ya no está en el gateway (se cierra la más vieja o se reinició). Empezá otra.',
  403: 'El gateway rechazó el pedido: falta el token local (CFDS_GATEWAY_TOKEN en el proxy).',
}
const errorText = (e: unknown) =>
  (e instanceof GatewayError && ERRORS[e.status]) ||
  `No se pudo hablar con el motor (${e instanceof Error ? e.message : String(e)}).`

const KINDS: [ReplayKind, string][] = [
  ['practice', 'Práctica'],
  // exámenes libres (sin lección); cortos para que los cuatro entren a 375 px
  ['levels', 'Niveles'],
  ['pivots', 'Pivotes'],
  ['trades', 'Operaciones'],
  // juzgar las reglas de Bruni contra la lente del motor (#968)
  ['bruni', 'Bruni'],
]

const button =
  'min-h-9 rounded-sm border border-border px-3 text-[12.5px] font-semibold hover:border-rule hover:bg-surface disabled:opacity-60'

export function ReplayView() {
  const [live, setLiveState] = useState<Live | null>(kept)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [seed, setSeed] = useState('')
  const [kind, setKind] = useState<ReplayKind>('practice')
  const [picked, setPicked] = useState<Picked>(null)
  const names = useInstrumentNames()
  const setLive = (l: Live | null) => {
    keep(l)
    setLiveState(l)
  }
  const run = async (task: () => Promise<void>) => {
    setBusy(true)
    setError(null)
    try {
      await task()
    } catch (e) {
      setError(errorText(e))
    } finally {
      setBusy(false)
    }
  }
  const start = (req: SessionRequest = { kind, ...(seed.trim() && { seed: seed.trim() }) }) =>
    run(async () => {
      setLive(fresh(await openReplay(req)))
    })
  const step = (n: number) =>
    live &&
    run(async () => {
      const st = await stepReplay(live.session.session_id, n)
      setLive({
        ...live,
        bars: withStep(live.bars, st),
        cursor: st.cursor,
        done: st.done,
        flow: withFlow(live.flow, st),
        vwap: withVwap(live.vwap, st),
      })
    })
  const mark = (req: MarkRequest) =>
    live &&
    run(async () => {
      const m = await markReplay(live.session.session_id, req)
      setLive({ ...live, marks: [...live.marks, m] })
    })
  const order = (req: OrderRequest) =>
    live &&
    run(async () => {
      const o = await orderReplay(live.session.session_id, req)
      setLive({ ...live, orders: [...live.orders, o] })
    })

  const answer = (req: FlowAnswerRequest) =>
    live &&
    run(async () => {
      const a = await answerFlow(live.session.session_id, req)
      const flow = live.flow && { ...live.flow, pending_touch: null }
      setLive({ ...live, answers: [...live.answers, a], flow })
    })

  const markVwap = (req: VwapAnswerRequest) =>
    live &&
    run(async () => {
      const a = await answerVwap(live.session.session_id, req)
      setLive({ ...live, vwapAnswers: [...live.vwapAnswers, a] })
    })

  const finish = () =>
    live &&
    run(async () => {
      const result = await finishReplay(live.session.session_id)
      // el examen de una lección: el motor ya guardó el intento; su progreso dice si se aprobó
      if (result.lesson_id !== null) await reloadAcademy()
      setLive({ ...live, result })
    })

  const alert = error && (
    <p role="alert" className="text-[12.5px] text-down">
      {error}
    </p>
  )
  if (!live) {
    // el replay libre (práctica y exámenes sin lección) tiene su candado en la Academia (#827)
    return (
      <ToolLock tool="tool.replay_practice" className="max-w-[72ch]">
        <section aria-labelledby="replay-empezar" className="panel grid max-w-[72ch] gap-3 p-3">
          <h2 id="replay-empezar" className="text-[15px] font-bold">
            Vela a vela, con velas del pasado
          </h2>
          <p className="text-[13px] leading-relaxed text-muted-foreground">
            El motor elige al azar el instrumento, el timeframe y la fecha, solo del período de
            investigación (nunca de los meses fuera de muestra). La fecha queda oculta hasta el
            final: el eje dice día y hora UTC. El cursor vive en el motor, así que nunca se ve una
            vela futura. Todo en simulación.
          </p>
          {/* si no entra (menos de 375 px), se desliza la caja, nunca la página */}
          <div className="max-w-full overflow-x-auto pb-0.5">
            <Segmented
              label="Qué hacer"
              options={KINDS.map(([, l]) => l)}
              value={KINDS.find(([k]) => k === kind)![1]}
              onChange={(l) => setKind(KINDS.find(([, x]) => x === l)![0])}
            />
          </div>
          <p className="text-[12px] text-muted-foreground">
            {kind === 'practice'
              ? 'Práctica: sin nota.'
              : kind === 'bruni'
                ? 'Bruni: el motor elige una sesión del US100 en 15 m; juzgás sus condiciones vela a vela y el motor las corrige contra su lente. Educativo: sus reglas no pasaron (lección 10.7).'
                : 'Examen libre (sin lección): el motor lo califica, primero el proceso; la nota todavía no se guarda en el progreso.'}
          </p>
          <label className="grid max-w-72 gap-1 text-[12px]">
            <span className="font-semibold">Semilla (opcional, para repetir una sesión)</span>
            <input
              inputMode="numeric"
              autoComplete="off"
              value={seed}
              onChange={(e) => setSeed(e.target.value.replace(/\D/g, ''))}
              className="min-h-9 rounded-sm border border-border bg-surface px-2 font-mono text-[13px]"
            />
          </label>
          <button
            type="button"
            disabled={busy}
            onClick={() => void start()}
            className="min-h-9 justify-self-start rounded-sm bg-primary px-3 text-[12.5px] font-bold text-primary-foreground disabled:opacity-60"
          >
            {busy ? 'Pidiendo la sesión…' : 'Empezar'}
          </button>
          {alert}
        </section>
      </ToolLock>
    )
  }

  const { session: s, bars, cursor, done, marks, orders, flow, answers, result } = live
  const vwap = live.vwap ?? null
  const vwapAnswers = live.vwapAnswers ?? []
  const closed = result !== null
  const lessonId = s.lesson_id
  const total = s.warmup_bars + s.exam_bars
  const digits = priceDigits(bars.slice(0, 50).flatMap((b) => [b.open, b.high, b.low, b.close]))
  const r = s.rules
  // la práctica de Bruni (#968): en su examen, o en una práctica del US100 en 15 m
  const bruni =
    s.kind === 'bruni' ||
    (s.kind === 'practice' && s.timeframe === '15m' && LENS_INSTRUMENTS.includes(s.instrument_id))
  // examen de flujo: el motor no deja avanzar con un toque sin respuesta (#981)
  const waiting = flow !== null && flow.pending_touch === cursor
  const onKey = (e: KeyboardEvent) => {
    const typing = e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement
    if (e.key === 'ArrowRight' && !busy && !done && !closed && !waiting && !typing) {
      e.preventDefault()
      void step(1)
    }
  }
  return (
    <section aria-label="Sesión de replay" className="grid min-w-0 gap-3" onKeyDown={onKey}>
      {lessonId !== null && <LessonExamBanner lessonId={lessonId} />}
      <dl className="panel flex flex-wrap gap-x-6 gap-y-1 px-2.5 py-2 text-[12px]">
        {[
          ['Instrumento', `${instrumentLabel(names, s.instrument_id)} · ${s.timeframe}`],
          ['Velas', s.source === 'futures' ? 'de futuros (costos del CFD)' : 'del CFD de IG'],
          ['Vela', `${cursor + 1} de ${total}`],
          ['Semilla', s.seed],
        ].map(([k, v]) => (
          <div key={k} className="flex gap-2">
            <dt className="text-muted-foreground">{k}</dt>
            <dd className="font-mono font-semibold">{v}</dd>
          </div>
        ))}
      </dl>
      <div
        className={cn(
          'grid min-w-0 grid-cols-[minmax(0,1fr)] gap-3',
          !closed && 'xl:grid-cols-[minmax(0,1fr)_20rem]',
        )}
      >
        <div className="grid min-w-0 content-start gap-3">
          <ReplayChart
            bars={bars}
            digits={digits}
            onPick={closed ? undefined : setPicked}
            lines={[
              // examen de flujo: los niveles de sesión que ya formó el motor
              ...(flow?.levels ?? vwap?.levels ?? []).map((l) => ({
                price: l.price,
                label: LEVEL_NAME[l.kind],
                tone: 'order' as const,
              })),
              // al terminar, los niveles del motor (calculados hasta el cursor del final)
              ...(result?.levels?.engine_levels ?? []).map((price) => ({
                price,
                label: 'motor',
                tone: 'order' as const,
              })),
              ...marks
                .filter((m) => m.kind === 'level')
                .map((m) => ({ price: m.price, label: `M${m.mark_id}`, tone: 'mark' as const })),
              ...orders.flatMap((o) =>
                (
                  [
                    [o.stop, 'stop'],
                    [o.target, 'obj.'],
                  ] as const
                ).flatMap(([p, l]) =>
                  p ? [{ price: p, label: `E${o.order_id} ${l}`, tone: 'order' as const }] : [],
                ),
              ),
            ]}
            series={vwap ? vwapSeries(vwap, bars) : []}
            points={marks.flatMap((m) =>
              m.bar_index === null
                ? []
                : [{ index: m.bar_index, price: m.price, label: `M${m.mark_id}` }],
            )}
          />
          <div
            role="group"
            aria-label="Avanzar velas"
            aria-keyshortcuts="ArrowRight"
            className="flex flex-wrap items-center gap-2"
          >
            {STEPS.map((n) => (
              <button
                key={n}
                type="button"
                disabled={busy || done || closed || waiting}
                onClick={() => void step(n)}
                className={button}
              >
                Avanzar {n}
              </button>
            ))}
            {!closed && (
              <button
                type="button"
                disabled={busy}
                onClick={() => void finish()}
                className="min-h-9 rounded-sm bg-primary px-3 text-[12.5px] font-bold text-primary-foreground disabled:opacity-60"
              >
                Terminar y calificar
              </button>
            )}
            {closed && lessonId !== null && (
              <button
                type="button"
                disabled={busy}
                onClick={() => void start({ kind: s.kind, lesson_id: lessonId })}
                className={button}
              >
                Otro intento del examen
              </button>
            )}
            <button type="button" disabled={busy} onClick={() => setLive(null)} className={button}>
              Nueva sesión
            </button>
            <span className="text-[11.5px] text-muted-foreground">
              → avanza una vela. Al terminar no se suman marcas ni entradas.
            </span>
          </div>
        </div>
        {!closed && (
          <div className="panel grid content-start gap-4 p-3">
            {bruni && (
              <BruniPractice
                sessionId={s.session_id}
                cursor={cursor}
                exam={s.kind === 'bruni'}
                busy={busy}
              />
            )}
            {vwap ? (
              <VwapPanel
                vwap={vwap}
                cursor={cursor}
                warmup={s.warmup_bars}
                answers={vwapAnswers}
                busy={busy}
                onAnswer={(r) => void markVwap(r)}
              />
            ) : flow ? (
              <FlowPanel
                flow={flow}
                cursor={cursor}
                answers={answers}
                busy={busy}
                onAnswer={(r) => void answer(r)}
              />
            ) : (
              <>
                <MarkForm picked={picked} busy={busy} onMark={(r) => void mark(r)} />
                <StudyTicket at={bars.at(-1)} busy={busy || done} onOrder={(r) => void order(r)} />
              </>
            )}
          </div>
        )}
      </div>
      {result && result.lesson_id !== null && (
        <LessonVerdict lessonId={result.lesson_id} gradedAt={result.graded_at} />
      )}
      {closed && (
        <ReplayResult
          result={result}
          names={names}
          digits={digits}
          barAt={(i) => {
            const b = bars.find((x) => x.index === i)
            return b ? barLabel(b) : `la vela ${i}`
          }}
        />
      )}
      {result?.bruni && <BruniResult grade={result.bruni} />}
      {alert}
      {done && !closed && (
        <p role="status" className="text-[13px] font-semibold">
          Llegaste a la última vela. Terminá para ver el resultado.
        </p>
      )}
      <SessionLog marks={marks} orders={orders} bars={bars} digits={digits} />
      <p className="text-[12px] text-muted-foreground">
        Reglas con las que se califica un examen
        {r.provisional ? ' (provisorias, del dueño)' : ''}: al menos {r.trades_per_exam} operaciones
        {r.pivots_per_exam !== undefined &&
          ` (o ${r.pivots_per_exam} pivotes en el de pivotes, marcados después de su confirmación)`}
        ; stop entre {decimal(r.stop_min_atr)} y {decimal(r.stop_max_atr)} ATR; riesgo de hasta{' '}
        {decimal(r.max_risk_pct)} % por operación; niveles con tolerancia de{' '}
        {decimal(r.level_tolerance_atr)} ATR.{' '}
        {s.kind === 'practice' && 'En la práctica no hay nota.'}
        {s.kind === 'flow' &&
          r.flow_touches_per_exam !== undefined &&
          ` En el de nivel + flujo: al menos ${r.flow_touches_per_exam} toques del motor y la nota de los toques al umbral de la Academia.`}
        {s.kind === 'vwap' &&
          r.vwap_setups_per_exam !== undefined &&
          ` En el del VWAP: al menos ${r.vwap_setups_per_exam} setups del motor y la nota de las marcas al umbral de la Academia (umbrales provisorios, a confirmar por el dueño).`}
      </p>
    </section>
  )
}
