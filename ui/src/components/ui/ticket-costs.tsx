/**
 * Costos previstos de una operación (#922, `ticket_costs.v1`): la **columna de costos** del ticket
 * (`tool.ticket_costs`, lección 2.1) y la **calculadora de costos** (`tool.cost_calculator`,
 * lección 2.4). Spread, slippage, comisión y financiación nocturna los calcula el motor con las
 * mismas funciones del backtest y del broker simulado; la UI los pide y los muestra, sin cuentas.
 */
import { useEffect, useId, useState, type FormEvent } from 'react'

import { Term } from '@/components/ui/term'
import { dateTimeUtc, decimal, parseDecimalInput, signed } from '@/lib/format'
import { instrumentLabel } from '@/lib/liquidity-api'
import type { CostQuery, TicketCosts } from '@/lib/paper-contracts'
import { cn } from '@/lib/utils'

/** Pide los costos al motor. `null`: no hay motor (maqueta sin gateway). */
export type CostsFetcher = (q: CostQuery, signal?: AbortSignal) => Promise<TicketCosts | null>

const SIDE = { long: 'largo', short: 'corto' } as const

function errorText(e: unknown): string {
  return e instanceof Error ? e.message : 'error desconocido'
}

/** El desglose que manda el motor. Montos en la moneda del instrumento. */
export function CostBreakdown({ costs: c, title }: { costs: TicketCosts; title: string }) {
  const nightsLabel =
    c.nights === 0 ? 'sin noches' : c.nights === 1 ? '1 noche' : `${c.nights} noches`
  return (
    <section
      aria-label={title}
      data-ticket-costs={c.instrument_id}
      className="rounded-2xl border border-border p-3 text-[12px]"
    >
      <p className="text-[13px] font-extrabold">{title}</p>
      <p className="mt-0.5 text-muted-foreground">
        {SIDE[c.side]} · {decimal(c.size)} por punto · a {decimal(c.reference)} · {nightsLabel}.
        Montos en la moneda del instrumento.
      </p>
      <dl className="mt-2.5 grid grid-cols-[1fr_auto] gap-x-3 gap-y-1.5 tabular-nums">
        <dt className="text-muted-foreground">
          <Term id="spread">Spread</Term> ({decimal(c.spread_points)} pts)
        </dt>
        <dd className="text-right font-bold">{decimal(c.spread, 2)}</dd>
        <dt className="text-muted-foreground">
          <Term id="slippage">Slippage</Term> (2 × {decimal(c.slippage_points)} pts)
        </dt>
        <dd className="text-right font-bold">{decimal(c.slippage, 2)}</dd>
        <dt className="text-muted-foreground">
          <Term id="comision">Comisión</Term> (entrada y salida)
        </dt>
        <dd className="text-right font-bold">{decimal(c.commission, 2)}</dd>
        <dt className="text-muted-foreground">
          <Term id="swap">Financiación</Term> por noche
        </dt>
        <dd className="text-right font-bold">{signed(c.funding_per_night, 2)}</dd>
        {c.nights > 0 && (
          <>
            <dt className="text-muted-foreground">Financiación de {nightsLabel}</dt>
            <dd className="text-right font-bold">{signed(c.funding, 2)}</dd>
          </>
        )}
        <dt className="border-t border-border pt-1.5 font-bold">Total previsto</dt>
        <dd className="border-t border-border pt-1.5 text-right font-extrabold">
          {decimal(c.total, 2)}
          <span className="block text-[11px] font-semibold text-muted-foreground">
            {decimal(c.total_points)} pts
            {c.total_account !== null && ` · ${decimal(c.total_account, 2)} € en la cuenta`}
          </span>
        </dd>
      </dl>
      <p className="mt-2 text-[11px] leading-snug text-muted-foreground">
        Es un supuesto, no una promesa: el slippage real puede ser mayor (por ejemplo en noticias).
        Financiación con tipo de referencia {decimal(c.benchmark_pct)} % y tasa administrativa{' '}
        {decimal(c.admin_fee_pct)} % anual; positiva paga, negativa cobra.
        {c.total_account === null && ' Sin tipo de cambio publicado: sin total en la cuenta.'} Datos
        de {dateTimeUtc(c.as_of)}.
      </p>
    </section>
  )
}

type Remote =
  | { status: 'loading' }
  | { status: 'ok'; costs: TicketCosts | null }
  | {
      status: 'error'
      message: string
    }

/**
 * Columna de costos del ticket: con el tamaño que aprobó el riesgo, el motor dice cuánto cuesta
 * entrar y salir (sin noches) y cuánto suma cada noche abierta.
 */
export function TicketCostColumn({ query, fetch }: { query: CostQuery; fetch: CostsFetcher }) {
  const key = `${query.instrument_id}|${query.side}|${query.size}|${query.nights}|${query.price ?? ''}`
  // la respuesta lleva la clave de su pedido: si no coincide con la actual, está cargando
  const [answer, setAnswer] = useState<{ key: string; remote: Remote } | null>(null)
  useEffect(() => {
    const ctl = new AbortController()
    fetch(query, ctl.signal)
      .then((costs) => setAnswer({ key, remote: { status: 'ok', costs } }))
      .catch((e: unknown) => {
        if (!ctl.signal.aborted)
          setAnswer({ key, remote: { status: 'error', message: errorText(e) } })
      })
    return () => ctl.abort()
    // la clave resume el pedido: el objeto cambia en cada render
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, fetch])
  const remote: Remote = answer?.key === key ? answer.remote : { status: 'loading' }
  if (remote.status === 'loading')
    return (
      <p aria-busy="true" className="text-[12px] text-muted-foreground">
        Pidiendo al motor los costos previstos…
      </p>
    )
  if (remote.status === 'error')
    return (
      <p role="alert" className="rounded-2xl border border-down/40 p-3 text-[12px]">
        <strong className="block font-bold text-down">No se pudieron pedir los costos.</strong>
        <span className="text-muted-foreground">{remote.message}</span>
      </p>
    )
  if (remote.costs === null)
    return (
      <p role="status" className="rounded-2xl border border-border p-3 text-[12px]">
        Sin gateway no hay costos: la UI no los calcula.
      </p>
    )
  return <CostBreakdown costs={remote.costs} title="Costos previstos (ida y vuelta)" />
}

/**
 * Calculadora de costos: se elige instrumento, lado, tamaño, noches y, si se quiere, un precio; el
 * motor devuelve el desglose. Sin precio usa el último cierre.
 */
export function CostCalculator({
  instruments,
  names = {},
  initialInstrument,
  maxNights,
  fetch,
}: {
  instruments: string[]
  names?: Record<string, string>
  initialInstrument: string
  /** tope de noches que acepta el motor (`[paper] costs_max_nights`) */
  maxNights?: number
  fetch: CostsFetcher
}) {
  const id = useId()
  const [instrument, setInstrument] = useState(initialInstrument)
  const [side, setSide] = useState<'long' | 'short'>('long')
  const [size, setSize] = useState('1')
  const [nights, setNights] = useState('1')
  const [price, setPrice] = useState('')
  const [invalid, setInvalid] = useState<string | null>(null)
  const [remote, setRemote] = useState<Remote | null>(null)

  const calc = async (e: FormEvent) => {
    e.preventDefault()
    const sz = parseDecimalInput(size)
    if (sz === null)
      return setInvalid('El tamaño tiene que ser un número positivo, por ejemplo 2,5.')
    if (!/^\d{1,4}$/.test(nights.trim()))
      return setInvalid('Las noches tienen que ser un entero, 0 si se cierra en el día.')
    const n = Number(nights.trim())
    if (maxNights !== undefined && n > maxNights)
      return setInvalid(`Como mucho ${maxNights} noches.`)
    const p = price.trim() ? parseDecimalInput(price) : undefined
    if (p === null) return setInvalid('El precio tiene que ser un número positivo o quedar vacío.')
    setInvalid(null)
    setRemote({ status: 'loading' })
    try {
      const costs = await fetch({ instrument_id: instrument, side, size: sz, nights: n, price: p })
      setRemote({ status: 'ok', costs })
    } catch (err) {
      setRemote({ status: 'error', message: errorText(err) })
    }
  }

  const field = 'mt-1 w-full rounded-xl border border-border bg-transparent px-2.5 py-1.5'
  return (
    <form onSubmit={calc} aria-label="Calculadora de costos" noValidate className="grid gap-3">
      <div className="grid grid-cols-2 gap-2 text-[12px]">
        <label className="col-span-2">
          <span className="text-muted-foreground">Instrumento</span>
          <select
            className={field}
            value={instrument}
            onChange={(e) => setInstrument(e.target.value)}
          >
            {instruments.map((i) => (
              <option key={i} value={i}>
                {instrumentLabel(names, i)}
              </option>
            ))}
          </select>
        </label>
        <fieldset className="col-span-2 grid grid-cols-2 gap-2">
          <legend className="sr-only">Lado</legend>
          {(['long', 'short'] as const).map((s) => (
            <button
              key={s}
              type="button"
              aria-pressed={side === s}
              onClick={() => setSide(s)}
              className={cn(
                'rounded-full border px-3 py-1.5 font-bold',
                side === s ? 'border-foreground bg-foreground/5' : 'border-border',
              )}
            >
              {s === 'long' ? 'Largo' : 'Corto'}
            </button>
          ))}
        </fieldset>
        <label>
          <span className="text-muted-foreground">Tamaño (por punto)</span>
          <input
            id={`${id}-size`}
            inputMode="decimal"
            className={field}
            value={size}
            onChange={(e) => setSize(e.target.value)}
          />
        </label>
        <label>
          <span className="text-muted-foreground">Noches</span>
          <input
            inputMode="numeric"
            className={field}
            value={nights}
            onChange={(e) => setNights(e.target.value)}
          />
        </label>
        <label className="col-span-2">
          <span className="text-muted-foreground">Precio (vacío: último cierre)</span>
          <input
            inputMode="decimal"
            className={field}
            value={price}
            onChange={(e) => setPrice(e.target.value)}
          />
        </label>
      </div>
      {invalid && (
        <p role="alert" className="text-[12px] font-semibold text-down">
          {invalid}
        </p>
      )}
      <button
        type="submit"
        disabled={remote?.status === 'loading'}
        className="rounded-full border border-border px-4 py-2 text-[13px] font-extrabold hover:bg-foreground/5 disabled:opacity-40"
      >
        {remote?.status === 'loading' ? 'Calculando…' : 'Calcular costos'}
      </button>
      {remote?.status === 'error' && (
        <p role="alert" className="rounded-2xl border border-down/40 p-3 text-[12px]">
          <strong className="block font-bold text-down">El motor no pudo calcularlos.</strong>
          <span className="text-muted-foreground">{remote.message}</span>
        </p>
      )}
      {remote?.status === 'ok' &&
        (remote.costs === null ? (
          <p role="status" className="rounded-2xl border border-border p-3 text-[12px]">
            Sin gateway no hay costos: la UI no los calcula.
          </p>
        ) : (
          <CostBreakdown costs={remote.costs} title="Costos calculados por el motor" />
        ))}
    </form>
  )
}
