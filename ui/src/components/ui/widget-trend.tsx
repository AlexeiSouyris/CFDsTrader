/**
 * Lección 4.3 (#925): la capa de tendencia de 1 h del motor sobre el gráfico de 15 m y la capa de
 * patrones. Cada vela se pinta de fondo según la tendencia de la última vela de 1 h cerrada
 * (`analysis.layers.trend_1h`), y los dobles techos y suelos se marcan en la vela del gatillo, con
 * sus dos extremos y el neckline (`analysis.layers.doubles`). Todo lo manda el motor
 * (`liquidity_view.v1`); la UI elige qué tramo de velas mostrar.
 */
import { ChevronLeft, ChevronRight } from 'lucide-react'
import { useEffect, useState } from 'react'

import {
  ReplayChart,
  type ChartBand,
  type ChartLine,
  type ChartPoint,
} from '@/components/ui/replay-chart'
import type { DoublePattern, TrendTone } from '@/lib/analysis-contracts'
import { viewWithLayers } from '@/lib/academy-view'
import { priceDigits } from '@/lib/format'
import type { LiquidityViewData } from '@/lib/liquidity-contracts'
import type { ReplayBar } from '@/lib/replay-contracts'

/** velas a la vista y cuánto se corre el tramo con cada botón */
const SPAN = 120
const STEP = 60

type Load =
  | { status: 'loading' }
  | { status: 'error'; message: string }
  | { status: 'ok'; view: LiquidityViewData }

export function TrendWidget() {
  const [load, setLoad] = useState<Load>({ status: 'loading' })
  useEffect(() => {
    const abort = new AbortController()
    viewWithLayers(SPAN / 2, abort.signal).then(
      (view) => setLoad({ status: 'ok', view }),
      (e: unknown) => {
        if (abort.signal.aborted) return
        setLoad({ status: 'error', message: e instanceof Error ? e.message : String(e) })
      },
    )
    return () => abort.abort()
  }, [])
  if (load.status === 'loading')
    return (
      <p role="status" className="text-[12.5px] text-muted-foreground">
        Pidiendo velas, tendencia y patrones al motor…
      </p>
    )
  if (load.status === 'error')
    return (
      <p role="alert" className="text-[12.5px] text-muted-foreground">
        {`No se pudo leer la vista del motor (${load.message}). Sin el motor no hay capas para mostrar.`}
      </p>
    )
  const layers = load.view.analysis?.layers
  if (!layers?.trend_1h)
    return (
      <p role="note" className="text-[12.5px] text-muted-foreground">
        El motor no mandó la capa de tendencia de 1 h para esta vista, así que no hay nada para
        mostrar.
      </p>
    )
  return <Chart view={load.view} trend={layers.trend_1h} doubles={layers.doubles} />
}

const TONE_TEXT = { up: 'alcista', down: 'bajista', neutral: 'neutral' } as const

function Chart({
  view,
  trend,
  doubles,
}: {
  view: LiquidityViewData
  trend: (TrendTone | null)[]
  doubles: DoublePattern[]
}) {
  const n = view.candles.length
  // el tramo termina en `end` (exclusivo): al empezar, en la última vela
  const [end, setEnd] = useState(n)
  const [chosen, setChosen] = useState<number | null>(null)
  const move = (to: number) => {
    setEnd(to)
    setChosen(null)
  }
  const from = Math.max(0, end - SPAN)
  const day0 = view.candles[from]?.start.slice(0, 10) ?? ''
  const bars: ReplayBar[] = view.candles.slice(from, end).map((c, k) => ({
    index: from + k,
    day: Math.round((Date.parse(c.start.slice(0, 10)) - Date.parse(day0)) / 86_400_000) + 1,
    time: c.start.slice(11, 16),
    open: c.open,
    high: c.high,
    low: c.low,
    close: c.close,
  }))
  const bands: ChartBand[] = trend.flatMap((tone, index) =>
    tone !== null && index >= from && index < end ? [{ index, tone }] : [],
  )
  const inView = doubles.filter((d) => d.first_index >= from && d.index < end)
  // uno con detalle (el elegido; al empezar, el último a la vista); los demás, solo su gatillo
  const pick = inView[Math.min(chosen ?? inView.length - 1, inView.length - 1)]
  const points: ChartPoint[] = inView.flatMap((d) =>
    d === pick
      ? [
          { index: d.first_index, price: d.first_price, label: '1' },
          { index: d.second_index, price: d.second_price, label: '2' },
          { index: d.index, price: d.neckline, label: 'gatillo' },
        ]
      : [{ index: d.index, price: d.neckline, label: '' }],
  )
  const lines: ChartLine[] = pick
    ? [{ price: pick.neckline, label: 'neckline', tone: 'order' }]
    : []
  const digits = priceDigits(bars.slice(-20).map((b) => b.close))
  const last = trend[end - 1]
  const nav =
    'inline-flex min-h-9 items-center gap-1 rounded-sm border border-border px-2.5 text-[12px] font-semibold hover:bg-surface disabled:opacity-40 sm:min-h-8'
  return (
    <div data-widget="trend" className="grid gap-2">
      <p className="max-w-[68ch] text-[12.5px] leading-relaxed">
        {view.instrument_id}, velas de 15 m. El fondo de cada vela es la tendencia de la última vela
        de 1 h <strong>cerrada</strong>: verde alcista, rojo bajista, gris neutral, sin color en el
        calentamiento. Los dobles techos y suelos se marcan en la vela del gatillo.
      </p>
      <ReplayChart
        bars={bars}
        digits={digits}
        height={300}
        bands={bands}
        points={points}
        lines={lines}
      />
      <dl className="flex flex-wrap gap-x-6 gap-y-1 text-[12.5px]" data-trend-summary>
        <div className="flex items-baseline gap-2">
          <dt className="text-muted-foreground">Tendencia de 1 h en la última vela a la vista</dt>
          <dd className="font-semibold">{last ? TONE_TEXT[last] : 'sin dato (calentamiento)'}</dd>
        </div>
        <div className="flex items-baseline gap-2">
          <dt className="text-muted-foreground">Dobles techos y suelos a la vista</dt>
          <dd className="font-mono font-semibold">{inView.length}</dd>
        </div>
        {pick && (
          <div className="flex items-baseline gap-2">
            <dt className="text-muted-foreground">Marcado</dt>
            <dd data-double-picked className="font-semibold">
              {pick.kind === 'top' ? 'doble techo' : 'doble suelo'} ({inView.indexOf(pick) + 1} de{' '}
              {inView.length}): extremos 1 y 2, gatillo y neckline
            </dd>
          </div>
        )}
      </dl>
      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          disabled={from === 0}
          onClick={() => move(Math.max(Math.min(SPAN, n), end - STEP))}
          className={nav}
        >
          <ChevronLeft aria-hidden="true" className="size-3.5" />
          Antes
        </button>
        {inView.length > 1 && (
          <button
            type="button"
            onClick={() => setChosen(((pick ? inView.indexOf(pick) : 0) + 1) % inView.length)}
            className={nav}
          >
            Otro doble
          </button>
        )}
        <button
          type="button"
          disabled={end >= n}
          onClick={() => move(Math.min(n, end + STEP))}
          className={nav}
        >
          Después
          <ChevronRight aria-hidden="true" className="size-3.5" />
        </button>
      </div>
      <p className="text-[12px] text-muted-foreground">
        Lo calcula el motor (tendencia de <code className="font-mono">config/indicators.toml</code>{' '}
        y dobles de <code className="font-mono">config/patterns.toml</code>). Un tramo es contexto,
        no una señal.
      </p>
    </div>
  )
}
