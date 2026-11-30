/**
 * «Lente Bruni» (#968): qué condición de las reglas de Gianluca Bruni se cumple en cada vela,
 * tal como lo decide el motor (`bruni_lens.v1`). La UI no calcula nada: solo lista los estados
 * y deja moverse de vela en vela. Educativa: nunca es una señal de operar.
 */
import { useState } from 'react'

import { focusLesson } from '@/lib/academy-locks'
import {
  A_LABELS,
  C_LABELS,
  SIDE_TEXT,
  STATUS_TEXT,
  label,
  type BruniLens,
  type LensCandle,
  type LensStatus,
} from '@/lib/bruni-lens'
import { dateTimeUtc } from '@/lib/format'
import { cn } from '@/lib/utils'

const MARK: Record<LensStatus, string> = {
  met: '✓',
  not_met: '✗',
  no_data: '?',
  not_applicable: '·',
}

const TONE: Record<LensStatus, string> = {
  met: 'text-up',
  not_met: 'text-down',
  no_data: 'text-muted-foreground',
  not_applicable: 'text-muted-foreground',
}

/** La nota que acompaña siempre a la lente. */
export function LensNote({ volume }: { volume: boolean }) {
  return (
    <aside aria-label="Aviso de la lente Bruni" data-lens-note className="grid gap-1 text-[12px]">
      <p>
        <strong>Educativo: no es una señal de operar.</strong> Muestra cómo leería el mercado
        Gianluca Bruni con sus reglas medibles. Esas reglas, probadas con nuestro método, no pasaron
        (H4.1, H4.2 y H4.3).{' '}
        <a
          href="#academia"
          onClick={() => focusLesson('10.7')}
          className="font-semibold underline underline-offset-2"
        >
          Ver la lección 10.7
        </a>
        .
      </p>
      {!volume && (
        <p className="text-muted-foreground">
          Esta fuente no trae volumen (el CFD de IG no lo tiene): el volumen «eficiente» y el perfil
          de la sesión salen «sin datos». Con volumen real: futuros de CME (NQ) o IBKR (MNQ).
        </p>
      )}
    </aside>
  )
}

function Row({ text, status }: { text: string; status: LensStatus }) {
  return (
    <li data-status={status} className="flex items-baseline gap-2 text-[12.5px]">
      <span
        aria-hidden
        className={cn('w-3 shrink-0 text-center font-mono font-bold', TONE[status])}
      >
        {MARK[status]}
      </span>
      <span className="min-w-0 flex-1">{text}</span>
      <span className={cn('shrink-0 font-mono text-[11px]', TONE[status])}>
        {STATUS_TEXT[status]}
      </span>
    </li>
  )
}

function Setup({ on, text }: { on: boolean; text: string }) {
  return (
    <p
      data-setup={on}
      className={cn(
        'mt-1 font-mono text-[11px] font-bold',
        on ? 'text-accent' : 'text-muted-foreground',
      )}
    >
      {on ? `Setup completo: ${text}` : 'Sin setup completo en esta vela'}
    </p>
  )
}

/** Las tres listas (A, C larga, C corta) de una vela. */
export function LensChecklist({ lens, candle }: { lens: BruniLens; candle: LensCandle }) {
  const { rules } = lens
  const p = candle.profile
  return (
    <div className="grid gap-4 md:grid-cols-3">
      <section aria-label="Estrategia A">
        <h4 className="text-[13px] font-semibold">
          Estrategia A: dos velas con cuerpo
          {candle.a.side ? ` (${SIDE_TEXT[candle.a.side]})` : ''}
        </h4>
        <ul className="mt-1 grid gap-0.5">
          {A_LABELS.map(([k, t]) => (
            <Row key={k} text={label(t, rules)} status={candle.a.conditions[k]} />
          ))}
        </ul>
        <Setup
          on={candle.a.setup}
          text={`stop ${candle.a.stop ?? '—'}, objetivo ${rules.target_r_a} R`}
        />
      </section>
      {(['long', 'short'] as const).map((side) => {
        const s = candle.c[side]
        return (
          <section key={side} aria-label={`Estrategia C ${SIDE_TEXT[side]}`}>
            <h4 className="text-[13px] font-semibold">
              Estrategia C, {SIDE_TEXT[side]}: perfil de volumen
            </h4>
            <ul className="mt-1 grid gap-0.5">
              {C_LABELS.map(([k, t]) => (
                <Row key={k} text={label(t, rules)} status={s.conditions[k]} />
              ))}
            </ul>
            <Setup
              on={s.setup}
              text={`stop ${s.stop ?? '—'}, objetivo ${rules.target_r_c} R o el extremo ${s.extreme ?? '—'}`}
            />
          </section>
        )
      })}
      <p className="font-mono text-[11px] text-muted-foreground md:col-span-3">
        Estructura: actual {candle.structure.current ? SIDE_TEXT[candle.structure.current] : '—'},
        periférica {candle.structure.peripheral ? SIDE_TEXT[candle.structure.peripheral] : '—'}
        {p
          ? ` · ayer: POC ${p.previous.poc}, VAH ${p.previous.vah}, VAL ${p.previous.val} · hoy: POC ${p.developing.poc}, VAH ${p.developing.vah}, VAL ${p.developing.val}`
          : ' · sin perfil de sesión'}
      </p>
    </div>
  )
}

/** La lente con un selector de vela (por omisión, la última cerrada). */
export function BruniLensPanel({ lens }: { lens: BruniLens }) {
  const n = lens.candles.length
  const [pick, setPick] = useState<number | null>(null)
  if (n === 0)
    return (
      <div className="grid gap-3">
        <LensNote volume={lens.volume} />
        <p className="text-[12.5px]">Todavía no hay velas para la lente.</p>
      </div>
    )
  const k = Math.min(pick ?? n - 1, n - 1)
  const candle = lens.candles[k]
  const setups = lens.candles.filter((c) => c.a.setup || c.c.long.setup || c.c.short.setup).length
  return (
    <div className="grid gap-3" data-bruni-lens>
      <LensNote volume={lens.volume} />
      <div className="flex flex-wrap items-center gap-2 text-[12px]">
        <button
          type="button"
          className="rounded-[4px] border border-border px-2 py-0.5"
          disabled={k === 0}
          onClick={() => setPick(k - 1)}
        >
          ← vela anterior
        </button>
        <span className="font-mono">
          {candle.start ? dateTimeUtc(candle.start) : `vela ${candle.index}`} ({k + 1} de {n})
        </span>
        <button
          type="button"
          className="rounded-[4px] border border-border px-2 py-0.5"
          disabled={k === n - 1}
          onClick={() => setPick(k + 1)}
        >
          vela siguiente →
        </button>
        <span className="text-muted-foreground">
          {setups} {setups === 1 ? 'vela con setup' : 'velas con setup'} en la ventana
        </span>
      </div>
      <LensChecklist lens={lens} candle={candle} />
    </div>
  )
}
