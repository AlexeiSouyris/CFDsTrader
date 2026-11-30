/**
 * Práctica de las reglas de Bruni en el replay (#968): el alumno juzga, en la vela del cursor,
 * cada condición de la estrategia C y el motor lo corrige al terminar contra la «Lente Bruni»
 * (`exam_result.v1`, bloque `bruni`). En una práctica se puede prender la lente del motor; en un
 * examen de Bruni queda oculta hasta terminar (si no, serían las respuestas). La UI no calcula
 * nada: manda lo que eligió el alumno y muestra lo que dice el motor.
 */
import { useEffect, useState } from 'react'

import { LensChecklist, LensNote } from '@/components/ui/bruni-lens-panel'
import { Segmented } from '@/components/ui/segmented'
import type { BruniLens } from '@/lib/bruni-lens'
import { decimal } from '@/lib/format'
import { judgeReplay, lensReplay } from '@/lib/replay-api'
import type {
  BruniGrade,
  JudgementKey,
  JudgementRequest,
  ReplayJudgement,
} from '@/lib/replay-contracts'
import { cn } from '@/lib/utils'

/** Las preguntas, en el orden en que Bruni las explica en la pizarra. */
const QUESTIONS: [JudgementKey, string][] = [
  ['structure', '¿La estructura actual va a favor de este lado?'],
  ['displacement', '¿El área de valor y el POC de hoy están más allá de los de ayer?'],
  ['value_area_return', '¿El precio ya volvió al área de valor de ayer?'],
  ['close_beyond_previous', '¿Esta vela cerró más allá de la anterior, con margen?'],
  ['close_beyond_value_area', '¿Cerró más allá del VAH (VAL en cortos), con margen?'],
  ['volume', '¿El volumen es «eficiente»?'],
  ['setup', '¿Se armó el setup completo?'],
]

const SIDES = ['Larga', 'Corta'] as const
const ANSWERS = ['—', 'Sí', 'No'] as const

const button =
  'min-h-9 rounded-sm border border-border px-3 text-[12.5px] font-semibold hover:border-rule hover:bg-surface disabled:opacity-60'

function JudgeForm({
  sessionId,
  cursor,
  busy,
  onJudged,
}: {
  sessionId: string
  cursor: number
  busy: boolean
  onJudged: (j: ReplayJudgement) => void
}) {
  const [side, setSide] = useState<(typeof SIDES)[number]>('Larga')
  const [answers, setAnswers] = useState<Partial<Record<JudgementKey, boolean>>>({})
  const [error, setError] = useState<string | null>(null)
  const send = async () => {
    setError(null)
    const req: JudgementRequest = { side: side === 'Larga' ? 'long' : 'short', answers }
    try {
      onJudged(await judgeReplay(sessionId, req))
      setAnswers({})
    } catch (e) {
      setError(
        `El motor no lo aceptó (una vez por vela y lado, y al menos una respuesta): ${
          e instanceof Error ? e.message : String(e)
        }`,
      )
    }
  }
  return (
    <form
      aria-label="Juzgar la vela del cursor"
      className="grid gap-2"
      onSubmit={(e) => {
        e.preventDefault()
        void send()
      }}
    >
      <h3 className="text-[13px] font-bold">Juzgá la vela {cursor + 1} como Bruni</h3>
      <Segmented
        label="Lado"
        options={[...SIDES]}
        value={side}
        onChange={(v) => setSide(v as (typeof SIDES)[number])}
      />
      {QUESTIONS.map(([key, text]) => {
        const v = answers[key]
        return (
          <label key={key} className="grid gap-0.5 text-[12px]">
            <span>{text}</span>
            <select
              value={v === undefined ? '—' : v ? 'Sí' : 'No'}
              onChange={(e) => {
                const x = e.target.value as (typeof ANSWERS)[number]
                setAnswers((a) => {
                  const next = { ...a }
                  if (x === '—') delete next[key]
                  else next[key] = x === 'Sí'
                  return next
                })
              }}
              className="min-h-8 rounded-sm border border-border bg-surface px-1 text-[12px]"
            >
              {ANSWERS.map((a) => (
                <option key={a}>{a}</option>
              ))}
            </select>
          </label>
        )
      })}
      <button
        type="submit"
        disabled={busy || Object.keys(answers).length === 0}
        className={cn(button, 'justify-self-start')}
      >
        Guardar el juicio
      </button>
      {error && (
        <p role="alert" className="text-[12px] text-down">
          {error}
        </p>
      )}
    </form>
  )
}

/** La lente del motor en la vela del cursor (se vuelve a pedir cuando avanza). */
function ReplayLens({ sessionId, cursor }: { sessionId: string; cursor: number }) {
  const [got, setGot] = useState<{ cursor: number; lens: BruniLens | string } | null>(null)
  useEffect(() => {
    let live = true
    lensReplay(sessionId)
      .then((lens) => live && setGot({ cursor, lens }))
      .catch(
        (e: unknown) =>
          live && setGot({ cursor, lens: e instanceof Error ? e.message : String(e) }),
      )
    return () => {
      live = false
    }
  }, [sessionId, cursor])
  if (!got || got.cursor !== cursor) return <p className="text-[12.5px]">Pidiendo la lente…</p>
  if (typeof got.lens === 'string')
    return <p className="text-[12.5px]">No se pudo leer la lente: {got.lens}</p>
  const candle = got.lens.candles.at(-1)
  return (
    <div className="grid gap-2" data-replay-lens>
      <LensNote volume={got.lens.volume} />
      {candle && <LensChecklist lens={got.lens} candle={candle} />}
    </div>
  )
}

/** Cómo le fue a cada juicio contra la lente (al terminar). */
export function BruniResult({ grade }: { grade: BruniGrade }) {
  const label = Object.fromEntries(QUESTIONS)
  return (
    <section aria-label="Juicios de las reglas de Bruni" className="grid gap-2">
      <h3 className="text-[13px] font-bold">Tus juicios contra la lente del motor</h3>
      <p className="text-[12.5px]">
        {grade.judged} {grade.judged === 1 ? 'vela juzgada' : 'velas juzgadas'} · {grade.correct} de{' '}
        {grade.counted} respuestas bien
        {grade.accuracy_pct !== null && ` (${decimal(grade.accuracy_pct)} %)`}. Solo cuenta lo que
        el motor puede decir: «sin datos» o «todavía no aplica» no cuentan.
      </p>
      <ul className="grid gap-1">
        {grade.judgements.map((j) => (
          <li key={j.judgement_id} className="text-[12px]">
            <strong>
              Vela {j.cursor + 1}, {j.side === 'long' ? 'larga' : 'corta'}:
            </strong>{' '}
            {j.answers
              .map(
                (a) =>
                  `${label[a.key] ?? a.key} ${a.answer ? 'sí' : 'no'} → ${
                    a.correct === null ? 'no cuenta' : a.correct ? 'bien' : 'mal'
                  }`,
              )
              .join(' · ')}
          </li>
        ))}
      </ul>
      <LensNote volume />
    </section>
  )
}

/** El panel de la práctica de Bruni durante la sesión. */
export function BruniPractice({
  sessionId,
  cursor,
  exam,
  busy,
}: {
  sessionId: string
  cursor: number
  /** en un examen de Bruni la lente queda oculta hasta terminar */
  exam: boolean
  busy: boolean
}) {
  const [judged, setJudged] = useState<ReplayJudgement[]>([])
  const [lensOn, setLensOn] = useState(false)
  return (
    <div className="grid gap-3" data-bruni-practice>
      <JudgeForm
        sessionId={sessionId}
        cursor={cursor}
        busy={busy}
        onJudged={(j) => setJudged((x) => [...x, j])}
      />
      <p className="text-[12px] text-muted-foreground">
        {judged.length} {judged.length === 1 ? 'juicio guardado' : 'juicios guardados'}. El motor
        los corrige al terminar contra la lente (con las mismas velas que veías).
      </p>
      {exam ? (
        <p className="text-[12px] text-muted-foreground">
          En el examen la lente del motor se ve recién al terminar.
        </p>
      ) : (
        <>
          <label className="flex items-center gap-2 text-[12.5px]">
            <input type="checkbox" checked={lensOn} onChange={(e) => setLensOn(e.target.checked)} />
            Ver la lente del motor en esta vela
          </label>
          {lensOn && <ReplayLens sessionId={sessionId} cursor={cursor} />}
        </>
      )}
    </div>
  )
}
