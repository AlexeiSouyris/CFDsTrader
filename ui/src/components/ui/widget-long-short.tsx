/**
 * Lección 1.2 (#925): una posición de ejemplo, larga o corta. Movés el precio de salida con el
 * deslizador y el motor calcula los puntos a favor y el resultado antes de costos
 * (`academy_position_pnl.v1`). La UI no hace la cuenta: muestra lo que vuelve.
 */
import { useEffect, useId, useState } from 'react'

import { Segmented } from '@/components/ui/segmented'
import { decimal, isNegative, parseDecimalInput, signed } from '@/lib/format'
import { fetchPositionPnl, type PositionPnl, type Side } from '@/lib/widget-pnl-api'
import { cn } from '@/lib/utils'

const SIDES = ['long', 'short'] as const
const SIDE_TEXT: Record<Side, string> = { long: 'Largo', short: 'Corto' }
/** cuántos puntos se puede mover el deslizador para cada lado de la entrada (es la escala del control) */
const SPAN = 100

type Calc =
  | { status: 'idle' }
  | { status: 'loading' }
  | { status: 'ok'; pnl: PositionPnl }
  | { status: 'error'; message: string }

export function LongShortWidget() {
  const id = useId()
  const [side, setSide] = useState<Side>('long')
  const [entryText, setEntryText] = useState('6000')
  const [sizeText, setSizeText] = useState('2')
  const entry = parseDecimalInput(entryText)
  const size = parseDecimalInput(sizeText)
  // el deslizador mueve el precio de salida en puntos enteros alrededor de la entrada
  const center = entry === null ? null : Math.round(Number(entry))
  const [exit, setExit] = useState(6025)
  const min = center === null ? 0 : Math.max(0, center - SPAN)
  const max = center === null ? 0 : center + SPAN
  const exitNow = Math.min(Math.max(exit, min), max)
  const [calc, setCalc] = useState<Calc>({ status: 'idle' })

  useEffect(() => {
    if (entry === null || size === null) return
    const abort = new AbortController()
    // espera a que el deslizador se quede quieto un momento antes de preguntarle al motor
    const t = setTimeout(() => {
      setCalc({ status: 'loading' })
      fetchPositionPnl({ side, size, entry, exit: String(exitNow) }, abort.signal).then(
        (pnl) => setCalc({ status: 'ok', pnl }),
        (e: unknown) => {
          if (abort.signal.aborted) return
          setCalc({ status: 'error', message: e instanceof Error ? e.message : String(e) })
        },
      )
    }, 150)
    return () => {
      clearTimeout(t)
      abort.abort()
    }
  }, [side, size, entry, exitNow])

  const field =
    'h-9 w-28 rounded-sm border border-border bg-background px-2 font-mono text-[13px] sm:h-8'
  return (
    <div data-widget="long-short" className="grid gap-3">
      <div className="flex flex-wrap items-end gap-x-4 gap-y-2">
        <Segmented
          label="Lado de la posición"
          options={SIDES}
          value={side}
          onChange={(v) => setSide(v as Side)}
          format={(o) => SIDE_TEXT[o as Side]}
        />
        <label className="grid gap-0.5 text-[11px] text-muted-foreground">
          Entrada
          <input
            inputMode="decimal"
            value={entryText}
            onChange={(e) => setEntryText(e.target.value)}
            aria-invalid={entry === null}
            className={field}
          />
        </label>
        <label className="grid gap-0.5 text-[11px] text-muted-foreground">
          Tamaño (€ por punto)
          <input
            inputMode="decimal"
            value={sizeText}
            onChange={(e) => setSizeText(e.target.value)}
            aria-invalid={size === null}
            className={field}
          />
        </label>
      </div>
      {entry === null || size === null ? (
        <p role="alert" className="text-[12.5px] text-down">
          Escribí una entrada y un tamaño mayores que cero.
        </p>
      ) : (
        <>
          <div className="grid gap-1">
            <label htmlFor={`${id}-exit`} className="flex items-baseline gap-2 text-[12.5px]">
              Precio de salida
              <span className="font-mono font-semibold">{decimal(String(exitNow))}</span>
            </label>
            <input
              id={`${id}-exit`}
              type="range"
              min={min}
              max={max}
              step={1}
              value={exitNow}
              onChange={(e) => setExit(Number(e.target.value))}
              className="w-full max-w-[52ch] accent-primary"
            />
          </div>
          <Result calc={calc} />
        </>
      )}
      <p className="max-w-[68ch] text-[12px] text-muted-foreground">
        Precios de ejemplo, no cotizaciones. Es el resultado antes de costos (spread, slippage y
        financiación, nivel 2). En un corto el precio puede subir sin techo: por eso el stop es
        obligatorio.
      </p>
    </div>
  )
}

function Result({ calc }: { calc: Calc }) {
  if (calc.status === 'error')
    return (
      <p role="alert" className="text-[12.5px] text-muted-foreground">
        {`No se pudo calcular en el motor (${calc.message}). Sin el motor no se muestra un resultado.`}
      </p>
    )
  if (calc.status !== 'ok')
    return (
      <p role="status" className="text-[12.5px] text-muted-foreground">
        Calculando en el motor…
      </p>
    )
  const { pnl } = calc
  const tone = isNegative(pnl.result) ? 'text-down' : /[1-9]/.test(pnl.result) ? 'text-up' : ''
  return (
    <dl
      aria-live="polite"
      data-pnl-result={pnl.result}
      className="flex flex-wrap gap-x-6 gap-y-1 text-[12.5px]"
    >
      <div className="flex items-baseline gap-2">
        <dt className="text-muted-foreground">Puntos a favor</dt>
        <dd className="font-mono font-semibold">{signed(pnl.points)}</dd>
      </div>
      <div className="flex items-baseline gap-2">
        <dt className="text-muted-foreground">Resultado antes de costos</dt>
        <dd className={cn('font-mono text-[15px] font-bold', tone)}>{signed(pnl.result)} €</dd>
      </div>
      <div className="flex items-baseline gap-2">
        <dt className="text-muted-foreground">Calculado por</dt>
        <dd>el motor</dd>
      </div>
    </dl>
  )
}
