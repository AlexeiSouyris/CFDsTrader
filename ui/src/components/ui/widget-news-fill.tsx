/**
 * Lección 2.3 (#925): el replay de un día con una publicación oficial fuerte (FOMC, CPI o empleo).
 * Avanzás vela por vela; al cierre de una vela mandás una compra o una venta, y la orden se
 * ejecuta en la apertura de la vela siguiente. El motor sortea el día (solo del período de
 * investigación) y calcula, para cada vela, cuánto se movió el precio entre ese cierre y la
 * apertura siguiente y el precio de la ejecución con medio spread y slippage
 * (`academy_news_fill.v1`). La UI muestra la fila de la vela elegida.
 */
import { ChevronRight, RefreshCw } from 'lucide-react'
import { useEffect, useState, type ReactNode } from 'react'

import { ReplayChart, type ChartPoint } from '@/components/ui/replay-chart'
import { Segmented } from '@/components/ui/segmented'
import { dateTimeUtc, decimal, priceDigits, signed } from '@/lib/format'
import type { ReplayBar } from '@/lib/replay-contracts'
import { fetchNewsFill, type NewsFill } from '@/lib/widget-news-api'

const SERIES: Record<NewsFill['release']['series'], string> = {
  fomc_statement: 'comunicado del FOMC',
  cpi: 'CPI (inflación de EE. UU.)',
  employment_situation: 'informe de empleo de EE. UU.',
}

type Load =
  { status: 'loading' } | { status: 'error'; message: string } | { status: 'ok'; data: NewsFill }

export function NewsFillWidget() {
  const [instrument, setInstrument] = useState<string | null>(null)
  const [draw, setDraw] = useState(0)
  const [load, setLoad] = useState<Load>({ status: 'loading' })
  useEffect(() => {
    const abort = new AbortController()
    fetchNewsFill({ instrument_id: instrument, seed: null }, abort.signal).then(
      (data) => setLoad({ status: 'ok', data }),
      (e: unknown) => {
        if (abort.signal.aborted) return
        setLoad({ status: 'error', message: e instanceof Error ? e.message : String(e) })
      },
    )
    return () => abort.abort()
  }, [instrument, draw])
  return (
    <div data-widget="news-fill" className="grid gap-3">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
        {load.status === 'ok' && (
          <Segmented
            label="Instrumento"
            options={load.data.instruments}
            value={load.data.instrument_id}
            onChange={setInstrument}
          />
        )}
        <button
          type="button"
          onClick={() => setDraw((d) => d + 1)}
          className="inline-flex min-h-9 items-center gap-1.5 rounded-sm border border-border px-2.5 text-[12px] font-semibold hover:bg-surface sm:min-h-8"
        >
          <RefreshCw aria-hidden="true" className="size-3.5" />
          Otro día
        </button>
      </div>
      {load.status === 'loading' && (
        <p role="status" className="text-[12.5px] text-muted-foreground">
          Pidiendo un día con noticia al motor…
        </p>
      )}
      {load.status === 'error' && (
        <p role="alert" className="text-[12.5px] text-muted-foreground">
          {`No se pudo pedir el día al motor (${load.message}). Sin el motor no se muestra nada inventado.`}
        </p>
      )}
      {load.status === 'ok' && (
        <Day key={`${load.data.seed}-${load.data.instrument_id}`} data={load.data} />
      )}
    </div>
  )
}

/** Las velas como las dibuja el gráfico del replay (número, día y hora UTC). */
function asBars(data: NewsFill): ReplayBar[] {
  return data.bars.map((b, index) => ({
    index,
    day: 1,
    time: b.start.slice(11, 16),
    open: b.open,
    high: b.high,
    low: b.low,
    close: b.close,
  }))
}

type Order = { at: number; side: 'long' | 'short' }

function Day({ data }: { data: NewsFill }) {
  const bars = asBars(data)
  const last = bars.length - 1
  const start = Math.max(0, data.release_index - 2)
  const [cursor, setCursor] = useState(start)
  const [order, setOrder] = useState<Order | null>(null)
  const digits = priceDigits(data.bars.map((b) => b.close))
  const shown = bars.slice(0, cursor + 1)
  const exec = order ? data.executions[order.at] : null
  const points: ChartPoint[] = []
  if (cursor >= data.release_index)
    points.push({
      index: data.release_index,
      price: data.bars[data.release_index]!.high,
      label: 'noticia',
    })
  if (order && exec && cursor > order.at)
    points.push({
      index: order.at + 1,
      price: order.side === 'long' ? exec.fill_long : exec.fill_short,
      label: order.side === 'long' ? 'compra' : 'venta',
    })
  const send = (side: Order['side']) => {
    setOrder({ at: cursor, side })
    setCursor((c) => Math.min(last, c + 1))
  }
  const btn =
    'inline-flex min-h-9 items-center gap-1 rounded-sm border border-border px-2.5 text-[12px] font-semibold hover:bg-surface disabled:opacity-40 sm:min-h-8'
  const canOrder = !order && cursor < last && data.executions[cursor] !== null
  return (
    <div className="grid gap-2">
      <p className="max-w-[68ch] text-[12.5px] leading-relaxed">
        {data.instrument_id}, velas de 15 m del futuro. Ese día salió el{' '}
        <strong>{SERIES[data.release.series]}</strong> a las{' '}
        <time dateTime={data.release.published_at}>{dateTimeUtc(data.release.published_at)}</time>.
        Mandá una orden al cierre de una vela y mirá a qué precio se ejecuta.
      </p>
      <ReplayChart bars={shown} digits={digits} height={280} points={points} />
      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          disabled={cursor >= last}
          onClick={() => setCursor((c) => Math.min(last, c + 1))}
          className={btn}
        >
          Siguiente vela
          <ChevronRight aria-hidden="true" className="size-3.5" />
        </button>
        <button type="button" disabled={!canOrder} onClick={() => send('long')} className={btn}>
          Comprar al cierre
        </button>
        <button type="button" disabled={!canOrder} onClick={() => send('short')} className={btn}>
          Vender al cierre
        </button>
      </div>
      <div aria-live="polite" data-news-fill className="min-h-5 text-[12.5px]">
        {order && exec ? (
          <dl className="grid max-w-[60ch] gap-1">
            <Row label={`Decidiste al cierre de las ${bars[order.at]!.time} UTC, viendo`}>
              {decimal(exec.decision_close, digits)}
            </Row>
            <Row label={`Se ejecutó en la apertura de las ${bars[order.at + 1]!.time} UTC`}>
              {decimal(exec.next_open, digits)}
            </Row>
            <Row label="El precio se movió en el medio">{signed(exec.moved_points)} puntos</Row>
            <Row
              label={`${order.side === 'long' ? 'Tu compra' : 'Tu venta'}, con medio spread y slippage (${decimal(data.adverse_points)} puntos en contra)`}
            >
              {/* con todos sus decimales: cortarlo escondería el costo */}
              {decimal(order.side === 'long' ? exec.fill_long : exec.fill_short)}
            </Row>
          </dl>
        ) : (
          <p className="text-muted-foreground">
            {cursor < data.release_index
              ? 'La noticia todavía no salió.'
              : 'Todavía no mandaste ninguna orden.'}
          </p>
        )}
      </div>
      <p className="max-w-[68ch] text-[12px] text-muted-foreground">
        Calculado por el motor con los costos del CFD del catálogo: spread de{' '}
        {decimal(data.spread_points)} puntos y el slippage de cada ejecución. El precio de la orden
        no es el precio que te dan.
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
