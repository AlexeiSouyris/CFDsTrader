/**
 * Lección 2.1 (#925): el spread dibujado sobre una vela real de 15 minutos. El motor sortea la
 * vela (solo del período de investigación, velas de los futuros) y manda el spread típico del CFD,
 * el rango, el spread como % del rango y, con un stop, el spread en R
 * (`academy_candle_spread.v1`). La UI dibuja la vela y una franja del alto del spread alrededor
 * del cierre (lo que separa BUY de SELL); los números son los del motor.
 */
import { RefreshCw } from 'lucide-react'
import { useEffect, useRef, useState, type ReactNode } from 'react'

import { Segmented } from '@/components/ui/segmented'
import { dateTimeUtc, decimal, parseDecimalInput, priceDigits } from '@/lib/format'
import { fetchCandleSpread, type CandleSpread } from '@/lib/widget-spread-api'

/** La última respuesta del motor y para qué pedido fue (`key`). */
type Result = { key: string | null; data: CandleSpread | null; error: string | null }

export function SpreadWidget() {
  const [instrument, setInstrument] = useState<string | null>(null)
  const [stopText, setStopText] = useState('4')
  const [stop, setStop] = useState<string | null>('4')
  const [draw, setDraw] = useState(0)
  // la semilla de la vela que se ve: cambiar el stop no cambia la vela
  const seed = useRef<string | null>(null)
  const [result, setResult] = useState<Result>({ key: null, data: null, error: null })
  const key = `${instrument}|${stop}|${draw}`

  // el stop se manda cuando dejás de escribir
  useEffect(() => {
    const t = setTimeout(
      () => setStop(stopText.trim() === '' ? null : parseDecimalInput(stopText)),
      250,
    )
    return () => clearTimeout(t)
  }, [stopText])
  const stopBad = stopText.trim() !== '' && parseDecimalInput(stopText) === null

  useEffect(() => {
    const abort = new AbortController()
    fetchCandleSpread(
      { instrument_id: instrument, seed: seed.current, stop_points: stop },
      abort.signal,
    ).then(
      (data) => {
        seed.current = data.seed
        setResult({ key, data, error: null })
      },
      (e: unknown) => {
        if (abort.signal.aborted) return
        const error = e instanceof Error ? e.message : String(e)
        setResult((r) => ({ key, data: r.data, error }))
      },
    )
    return () => abort.abort()
  }, [instrument, stop, draw, key])

  const loading = result.key !== key
  const { data } = result
  const state = {
    status: loading ? 'loading' : result.error ? 'error' : 'ok',
    message: result.error,
  }
  const field =
    'h-9 w-24 rounded-sm border border-border bg-background px-2 font-mono text-[13px] sm:h-8'
  return (
    <div data-widget="spread" className="grid gap-3">
      <div className="flex flex-wrap items-end gap-x-4 gap-y-2">
        {data && (
          <Segmented
            label="Instrumento"
            options={data.instruments}
            value={data.instrument_id}
            onChange={(v) => {
              seed.current = null
              setInstrument(v)
            }}
          />
        )}
        <label className="grid gap-0.5 text-[11px] text-muted-foreground">
          Stop (puntos)
          <input
            inputMode="decimal"
            value={stopText}
            onChange={(e) => setStopText(e.target.value)}
            aria-invalid={stopBad}
            className={field}
          />
        </label>
        <button
          type="button"
          onClick={() => {
            seed.current = null
            setDraw((d) => d + 1)
          }}
          className="inline-flex min-h-9 items-center gap-1.5 rounded-sm border border-border px-2.5 text-[12px] font-semibold hover:bg-surface sm:min-h-8"
        >
          <RefreshCw aria-hidden="true" className="size-3.5" />
          Otra vela
        </button>
      </div>
      {stopBad && (
        <p role="alert" className="text-[12.5px] text-down">
          El stop tiene que ser un número mayor que cero (o vacío).
        </p>
      )}
      {state.status === 'error' && (
        <p role="alert" className="text-[12.5px] text-muted-foreground">
          {`No se pudo pedir la vela al motor (${state.message ?? ''}). Sin el motor no se muestra nada inventado.`}
        </p>
      )}
      {!data && state.status === 'loading' && (
        <p role="status" className="text-[12.5px] text-muted-foreground">
          Pidiendo una vela al motor…
        </p>
      )}
      {data && (
        <div
          aria-busy={state.status === 'loading'}
          className="grid items-start gap-3 sm:grid-cols-[minmax(0,15rem)_minmax(0,1fr)]"
        >
          <CandleFigure data={data} />
          <Numbers data={data} />
        </div>
      )}
    </div>
  )
}

const W = 240
const H = 220
const PAD = 18

/** La vela y la franja del spread. Solo dibuja: lleva los precios del motor a la pantalla. */
function CandleFigure({ data }: { data: CandleSpread }) {
  const { candle } = data
  const [o, h, l, c, s] = [
    candle.open,
    candle.high,
    candle.low,
    candle.close,
    data.spread_points,
  ].map(Number)
  const top = Math.max(h, c + s / 2)
  const bottom = Math.min(l, c - s / 2)
  const span = top - bottom || 1
  const y = (p: number) => PAD + ((top - p) / span) * (H - 2 * PAD)
  const up = c >= o
  const x = W / 2 - 40
  const digits = priceDigits([candle.open, candle.high, candle.low, candle.close])
  return (
    <figure className="grid gap-1">
      <svg
        role="img"
        aria-label={`Vela de 15 minutos de ${data.instrument_id}: máximo ${decimal(candle.high, digits)}, mínimo ${decimal(candle.low, digits)}, cierre ${decimal(candle.close, digits)}; franja del spread de ${decimal(data.spread_points)} puntos alrededor del cierre`}
        viewBox={`0 0 ${W} ${H}`}
        className="h-auto w-full max-w-[15rem]"
      >
        <line
          x1={x}
          x2={x}
          y1={y(h)}
          y2={y(l)}
          stroke="var(--muted-foreground)"
          strokeWidth="1.5"
        />
        <rect
          x={x - 14}
          width="28"
          y={y(Math.max(o, c))}
          height={Math.max(1.5, Math.abs(y(o) - y(c)))}
          fill={up ? 'var(--chart-up)' : 'var(--chart-down)'}
        />
        <rect
          data-spread-band
          x={x - 34}
          width="134"
          y={y(c + s / 2)}
          height={Math.max(2, y(c - s / 2) - y(c + s / 2))}
          fill="var(--accent)"
          fillOpacity="0.35"
          stroke="var(--accent)"
          strokeWidth="1"
        />
        <text x={x + 36} y={y(c + s / 2) - 4} fontSize="10" fill="var(--foreground)">
          BUY
        </text>
        <text x={x + 36} y={y(c - s / 2) + 12} fontSize="10" fill="var(--foreground)">
          SELL
        </text>
      </svg>
      <figcaption className="text-[11px] text-muted-foreground">
        {data.instrument_id} · vela de 15 m del futuro ·{' '}
        <time dateTime={candle.start}>{dateTimeUtc(candle.start)}</time>
      </figcaption>
    </figure>
  )
}

function Numbers({ data }: { data: CandleSpread }) {
  return (
    <div className="grid content-start gap-2">
      <dl data-spread-numbers className="grid gap-1 text-[12.5px]">
        <Row label="Rango de la vela (máximo − mínimo)">{decimal(data.range_points)} puntos</Row>
        <Row label="Spread típico del CFD">{decimal(data.spread_points)} puntos</Row>
        <Row label="El spread es, del rango de la vela">
          {data.spread_pct_of_range === null
            ? 'la vela no se movió'
            : `${decimal(data.spread_pct_of_range)} %`}
        </Row>
        <Row label="El spread, en R">
          {data.spread_r === null || data.stop_points === null
            ? 'poné un stop'
            : `${decimal(data.spread_r)} R con un stop de ${decimal(data.stop_points)} puntos`}
        </Row>
      </dl>
      <p className="max-w-[60ch] text-[12px] text-muted-foreground">
        Calculado por el motor. Es el spread típico de la sesión regular (el del catálogo); fuera de
        ella suele ser mayor. La vela es del futuro y el spread, el del CFD, como en el replay.
      </p>
    </div>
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
