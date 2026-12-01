/**
 * Examen de replay «fade de la desviación VWAP» (#1089, lección 11.8). El motor manda el VWAP de
 * sesión con sus bandas y los niveles de sesión, calculados solo con las velas hasta el cursor
 * (`replay_session.v1#/$defs/vwap`). Acá se marca, en la vela del cursor, de qué lado es el setup y
 * dónde queda el objetivo (`replay_vwap_answer.v1`). La UI no detecta setups ni calcula el VWAP: lo
 * dibuja como lo mandó el motor, y nada dice si se acertó hasta terminar
 * (`exam_result.v1#/properties/vwap`).
 */
import { Check, X } from 'lucide-react'
import { useState } from 'react'

import { decimal } from '@/lib/format'
import type {
  FadeSide,
  VwapAnswer,
  VwapAnswerRequest,
  VwapExamView,
  VwapGrade,
} from '@/lib/replay-contracts'
import { cn } from '@/lib/utils'

const SIDE_TEXT: Record<FadeSide, string> = {
  short: 'Fade corto (estirado arriba)',
  long: 'Fade largo (estirado abajo)',
}

const btn =
  'min-h-9 rounded-sm border border-border px-3 text-[12.5px] font-semibold hover:border-rule hover:bg-surface disabled:opacity-60'

/** El panel del examen: marcar el setup de la vela del cursor, una vez por vela. */
export function VwapPanel({
  vwap,
  cursor,
  warmup,
  answers,
  busy,
  onAnswer,
}: {
  vwap: VwapExamView
  cursor: number
  warmup: number
  answers: VwapAnswer[]
  busy: boolean
  onAnswer: (req: VwapAnswerRequest) => void
}) {
  const marked = answers.some((a) => a.bar_index === cursor)
  const p = vwap.params
  return (
    <section aria-label="Setup del VWAP" className="grid content-start gap-2.5">
      <h3 className="text-[13px] font-bold">Fade de la desviación VWAP</h3>
      {cursor < warmup ? (
        <p role="status" className="text-[12.5px] text-muted-foreground">
          Calentamiento: avanzá hasta la apertura de la sesión, donde empieza el VWAP.
        </p>
      ) : marked ? (
        <p role="status" className="text-[12.5px] text-muted-foreground">
          Ya marcaste esta vela. Avanzá.
        </p>
      ) : (
        // un formulario nuevo por vela
        <SetupForm key={cursor} busy={busy} onAnswer={onAnswer} />
      )}
      <p className="text-[11.5px] text-muted-foreground">
        Marcas: {answers.length}. Un setup del motor: la vela cerrada toca un nivel de sesión
        (tolerancia {decimal(p.touch_tolerance_atr)} × ATR({p.atr_period})) y llega a la banda de{' '}
        {decimal(p.band_sigma)}σ; el objetivo vale a menos de {decimal(p.target_tolerance_atr)} ATR
        del VWAP. Marcar velas que no lo son baja la nota. Umbrales provisorios, a confirmar por el
        dueño. No se dice si acertaste hasta terminar.
      </p>
    </section>
  )
}

function SetupForm({
  busy,
  onAnswer,
}: {
  busy: boolean
  onAnswer: (req: VwapAnswerRequest) => void
}) {
  const [side, setSide] = useState<FadeSide | null>(null)
  const [target, setTarget] = useState('')
  const ok = side !== null && /^\d+(\.\d+)?$/.test(target) && Number(target) > 0
  return (
    <div className="grid gap-2" data-testid="vwap-setup">
      <fieldset className="grid gap-1">
        <legend className="text-[12.5px] font-semibold">
          ¿Esta vela es un setup? ¿De qué lado?
        </legend>
        <div className="flex flex-wrap gap-1.5">
          {(['short', 'long'] as FadeSide[]).map((s) => (
            <button
              key={s}
              type="button"
              aria-pressed={side === s}
              onClick={() => setSide(s)}
              className={cn(btn, side === s && 'bg-primary text-primary-foreground')}
            >
              {SIDE_TEXT[s]}
            </button>
          ))}
        </div>
      </fieldset>
      <label className="grid max-w-56 gap-1 text-[12.5px]">
        <span className="font-semibold">Objetivo (el VWAP de esta vela)</span>
        <input
          inputMode="decimal"
          autoComplete="off"
          value={target}
          onChange={(e) => setTarget(e.target.value.replace(',', '.').replace(/[^\d.]/g, ''))}
          className="min-h-9 rounded-sm border border-border bg-surface px-2 font-mono text-[13px]"
        />
      </label>
      <button
        type="button"
        disabled={!ok || busy}
        onClick={() => ok && onAnswer({ side, target })}
        className="min-h-9 justify-self-start rounded-sm bg-primary px-3 text-[12.5px] font-bold text-primary-foreground disabled:opacity-60"
      >
        Marcar setup
      </button>
      <p className="text-[11.5px] text-muted-foreground">
        Si no es un setup, no marques nada y avanzá.
      </p>
    </div>
  )
}

/** `exam_result.v1#/properties/vwap`: cada setup del motor y cada marca. */
export function VwapResult({
  g,
  pct,
  barAt,
}: {
  g: VwapGrade
  pct: (p: string | null) => string
  barAt: (i: number) => string
}) {
  const ok = (v: boolean) => {
    const Icon = v ? Check : X
    return <Icon aria-label={v ? 'bien' : 'mal'} className="inline size-3.5 align-[-2px]" />
  }
  return (
    <>
      <dl className="grid grid-cols-2 gap-x-4 gap-y-1 text-[12.5px] sm:grid-cols-5">
        {[
          ['Setups del motor', String(g.setups)],
          ['Marcas', String(g.answered)],
          ['Aciertos', String(g.correct)],
          ['Marcas sin setup', String(g.false_marks)],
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
            <li key={t.bar_index} data-testid="vwap-item">
              <span className="font-semibold">{barAt(t.bar_index)}</span> · motor:{' '}
              {t.setup.length ? t.setup.map((s) => SIDE_TEXT[s]).join(' y ') : 'no es setup'}
              {t.vwap !== null && `, VWAP ${decimal(t.vwap)}`}.{' '}
              {t.answer ? (
                <span className="text-muted-foreground">
                  Vos: {ok(t.side_ok)} {SIDE_TEXT[t.answer.side]}, {ok(t.target_ok)} objetivo{' '}
                  {decimal(t.answer.target)}.
                </span>
              ) : (
                <span className="text-muted-foreground">Sin marca: no acierta.</span>
              )}
            </li>
          ))}
        </ul>
      )}
      <p className="text-[12px] text-muted-foreground">
        El nivel de sesión reemplaza al de gamma, que no tenemos, y no hubo confirmación por
        absorción: es una práctica de la ubicación y del objetivo, no la receta completa. Es una
        lectura del pasado, no una señal.
      </p>
    </>
  )
}
