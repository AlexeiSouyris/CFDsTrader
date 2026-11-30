/**
 * Lección 2.2 (#925): el deslizador de noches de la financiación nocturna. Elegís instrumento,
 * lado, tamaño, precio y el día, y el motor calcula con el tipo de referencia que estaba vigente
 * ese día en la serie guardada (`GET /api/v1/paper/costs` con `at`, `ticket_costs.v1`, las mismas
 * funciones que el backtest y el paper). La UI no hace la cuenta: muestra lo que vuelve.
 */
import { useEffect, useId, useState, type ReactNode } from 'react'

import { Segmented } from '@/components/ui/segmented'
import { decimal, isNegative, parseDecimalInput, signed } from '@/lib/format'
import { fetchInstruments } from '@/lib/liquidity-api'
import { fetchCosts } from '@/lib/paper-api'
import type { TicketCosts } from '@/lib/paper-contracts'
import { cn } from '@/lib/utils'

type Side = 'long' | 'short'
const SIDES = ['long', 'short'] as const
const SIDE_TEXT: Record<Side, string> = { long: 'Largo', short: 'Corto' }
/** tope del deslizador (es la escala del control; el motor tiene el suyo en config) */
const MAX_NIGHTS = 30

/** Ayer en UTC (AAAA-MM-DD): el último día que ya terminó. Es una fecha del calendario. */
const yesterday = () => new Date(Date.now() - 86_400_000).toISOString().slice(0, 10)

type Result = { key: string | null; data: TicketCosts | null; error: string | null }

export function FundingWidget() {
  const id = useId()
  const [instruments, setInstruments] = useState<string[]>([])
  const [instrument, setInstrument] = useState<string | null>(null)
  const [side, setSide] = useState<Side>('long')
  const [sizeText, setSizeText] = useState('1')
  const [priceText, setPriceText] = useState('6000')
  const [day, setDay] = useState(yesterday)
  const [nights, setNights] = useState(1)
  const [result, setResult] = useState<Result>({ key: null, data: null, error: null })
  const size = parseDecimalInput(sizeText)
  const price = parseDecimalInput(priceText)
  const dayOk = /^\d{4}-\d{2}-\d{2}$/.test(day) && day <= yesterday()

  useEffect(() => {
    const abort = new AbortController()
    fetchInstruments(abort.signal).then(
      (i) => {
        setInstruments(i.instruments.map((x) => x.id))
        setInstrument((cur) => cur ?? i.default_instrument)
      },
      () => {},
    )
    return () => abort.abort()
  }, [])

  const key = `${instrument}|${side}|${size}|${price}|${day}|${nights}`
  const ready = instrument !== null && size !== null && price !== null && dayOk
  useEffect(() => {
    if (!ready) return
    const abort = new AbortController()
    const t = setTimeout(() => {
      fetchCosts(
        { instrument_id: instrument, side, size, price, nights, at: day },
        abort.signal,
      ).then(
        (data) => setResult({ key, data, error: null }),
        (e: unknown) => {
          if (abort.signal.aborted) return
          setResult({ key, data: null, error: e instanceof Error ? e.message : String(e) })
        },
      )
    }, 150)
    return () => {
      clearTimeout(t)
      abort.abort()
    }
  }, [ready, instrument, side, size, price, day, nights, key])

  const field =
    'h-9 rounded-sm border border-border bg-background px-2 font-mono text-[13px] sm:h-8'
  const current = result.key === key ? result : null
  return (
    <div data-widget="funding" className="grid gap-3">
      <div className="flex flex-wrap items-end gap-x-4 gap-y-2">
        {instruments.length > 0 && instrument && (
          <label className="grid gap-0.5 text-[11px] text-muted-foreground">
            Instrumento
            <select
              value={instrument}
              onChange={(e) => setInstrument(e.target.value)}
              className={cn(field, 'w-28 font-sans')}
            >
              {instruments.map((i) => (
                <option key={i} value={i}>
                  {i}
                </option>
              ))}
            </select>
          </label>
        )}
        <Segmented
          label="Lado de la posición"
          options={SIDES}
          value={side}
          onChange={(v) => setSide(v as Side)}
          format={(o) => SIDE_TEXT[o as Side]}
        />
        <label className="grid gap-0.5 text-[11px] text-muted-foreground">
          Tamaño (por punto)
          <input
            inputMode="decimal"
            value={sizeText}
            onChange={(e) => setSizeText(e.target.value)}
            aria-invalid={size === null}
            className={cn(field, 'w-20')}
          />
        </label>
        <label className="grid gap-0.5 text-[11px] text-muted-foreground">
          Precio de cierre
          <input
            inputMode="decimal"
            value={priceText}
            onChange={(e) => setPriceText(e.target.value)}
            aria-invalid={price === null}
            className={cn(field, 'w-24')}
          />
        </label>
        <label className="grid gap-0.5 text-[11px] text-muted-foreground">
          Día del tipo de referencia
          <input
            type="date"
            value={day}
            max={yesterday()}
            onChange={(e) => setDay(e.target.value)}
            aria-invalid={!dayOk}
            className={cn(field, 'w-40')}
          />
        </label>
      </div>
      <div className="grid gap-1">
        <label htmlFor={`${id}-nights`} className="flex items-baseline gap-2 text-[12.5px]">
          Noches con la posición abierta
          <span className="font-mono font-semibold">{nights}</span>
        </label>
        <input
          id={`${id}-nights`}
          type="range"
          min={0}
          max={MAX_NIGHTS}
          step={1}
          value={nights}
          onChange={(e) => setNights(Number(e.target.value))}
          className="w-full max-w-[52ch] accent-primary"
        />
      </div>
      {!ready ? (
        <p role="alert" className="text-[12.5px] text-down">
          Escribí un tamaño y un precio mayores que cero, y elegí un día que ya terminó.
        </p>
      ) : current?.error ? (
        <p role="alert" className="text-[12.5px] text-muted-foreground">
          {`No se pudo calcular en el motor (${current.error}). Sin el motor no se muestra un resultado.`}
        </p>
      ) : current?.data ? (
        <Numbers data={current.data} />
      ) : (
        <p role="status" className="text-[12.5px] text-muted-foreground">
          Calculando en el motor…
        </p>
      )}
      <p className="max-w-[68ch] text-[12px] text-muted-foreground">
        Precios de ejemplo. El tipo es el de la serie guardada que usan el backtest y el paper, el
        vigente al final del día elegido; la tasa administrativa es la del catálogo. Positivo es un
        costo; negativo, un cobro.
      </p>
    </div>
  )
}

function Numbers({ data }: { data: TicketCosts }) {
  const tone = (v: string) => (isNegative(v) ? 'text-up' : /[1-9]/.test(v) ? 'text-down' : '')
  return (
    <dl aria-live="polite" data-funding className="grid max-w-[60ch] gap-1 text-[12.5px]">
      <Row label={`Tipo de referencia vigente el ${data.as_of.slice(0, 10)}`}>
        {decimal(data.benchmark_pct)} %
      </Row>
      <Row label="Tasa administrativa del CFD">{decimal(data.admin_fee_pct)} %</Row>
      <Row label="Financiación por noche">
        <span className={tone(data.funding_per_night)}>{signed(data.funding_per_night)}</span>
      </Row>
      <Row label={`Financiación de ${data.nights} ${data.nights === 1 ? 'noche' : 'noches'}`}>
        <span className={cn('text-[15px] font-bold', tone(data.funding))}>
          {signed(data.funding)}
        </span>
      </Row>
    </dl>
  )
}

function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex flex-wrap items-baseline justify-between gap-x-3 border-b border-border pb-1">
      <dt className="text-muted-foreground">{label}</dt>
      <dd className="font-mono font-semibold">{children}</dd>
    </div>
  )
}
