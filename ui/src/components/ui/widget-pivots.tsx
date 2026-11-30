/**
 * Lección 4.1 (#925): el pivote «aparece» recién en la vela que lo confirma. Pide al motor la
 * vista de 15 m del instrumento por omisión (o del primero del catálogo que tenga velas) (`liquidity_view.v1`, con la capa de pivotes de
 * `analysis.layers`, #921) y la recorre vela por vela: a la vista quedan solo las velas hasta el
 * cursor y los pivotes que el motor ya confirmó en ese momento (`confirmed_index ≤ cursor`). La UI
 * no busca pivotes: filtra los que mandó el motor por la vela en que se confirman.
 */
import { ChevronRight, ChevronsRight, RotateCcw } from 'lucide-react'
import { useEffect, useState } from 'react'

import { ReplayChart, type ChartPoint } from '@/components/ui/replay-chart'
import type { SwingPivot } from '@/lib/analysis-contracts'
import { decimal, priceDigits } from '@/lib/format'
import { fetchInstruments, fetchLiquidityView } from '@/lib/liquidity-api'
import type { LiquidityViewData } from '@/lib/liquidity-contracts'
import type { ReplayBar } from '@/lib/replay-contracts'

/** velas del recorrido (las últimas de la vista) y cuántas se ven al empezar */
const WINDOW = 120
const START = 30

type Load =
  | { status: 'loading' }
  | { status: 'error'; message: string }
  | { status: 'ok'; view: LiquidityViewData }

export function PivotsWidget() {
  const [load, setLoad] = useState<Load>({ status: 'loading' })
  useEffect(() => {
    const abort = new AbortController()
    // el instrumento por omisión y, si no tiene velas de 15 m con capas, el siguiente del catálogo
    const firstWithLayers = async () => {
      const i = await fetchInstruments(abort.signal)
      const ids = [i.default_instrument, ...i.instruments.map((x) => x.id)]
      let last: LiquidityViewData | null = null
      for (const id of [...new Set(ids)]) {
        last = await fetchLiquidityView(id, '15m', abort.signal)
        if (last.analysis?.layers && last.candles.length > START) return last
      }
      if (!last) throw new Error('el catálogo no tiene instrumentos')
      return last
    }
    firstWithLayers().then(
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
        Pidiendo velas y pivotes al motor…
      </p>
    )
  if (load.status === 'error')
    return (
      <p role="alert" className="text-[12.5px] text-muted-foreground">
        {`No se pudo leer la vista del motor (${load.message}). Sin el motor no hay pivotes para mostrar.`}
      </p>
    )
  const layers = load.view.analysis?.layers
  if (!layers || load.view.candles.length < START + 1)
    return (
      <p role="note" className="text-[12.5px] text-muted-foreground">
        El motor no mandó la capa de pivotes para esta vista (solo la arma con velas de 15 m), así
        que no hay recorrido para mostrar.
      </p>
    )
  return <Walk view={load.view} pivots={layers.pivots} strength={layers.pivot_strength} />
}

/** Las velas de la vista como las dibuja el gráfico del replay (índice de la vista, día y hora UTC). */
function asBars(view: LiquidityViewData, from: number): ReplayBar[] {
  const day0 = view.candles[from]?.start.slice(0, 10)
  return view.candles.slice(from).map((c, k) => ({
    index: from + k,
    day: day0
      ? Math.round((Date.parse(c.start.slice(0, 10)) - Date.parse(day0)) / 86_400_000) + 1
      : 1,
    time: c.start.slice(11, 16),
    open: c.open,
    high: c.high,
    low: c.low,
    close: c.close,
  }))
}

function Walk({
  view,
  pivots,
  strength,
}: {
  view: LiquidityViewData
  pivots: SwingPivot[]
  strength: number
}) {
  const from = Math.max(0, view.candles.length - WINDOW)
  const bars = asBars(view, from)
  const last = bars.length - 1
  const [cursor, setCursor] = useState(Math.min(START, last))
  const shown = bars.slice(0, cursor + 1)
  const at = bars[cursor]!.index
  // los que el motor ya confirmó en esta vela o antes, de las velas a la vista
  const confirmed = pivots.filter((p) => p.index >= from && p.confirmed_index <= at)
  const now = confirmed.filter((p) => p.confirmed_index === at)
  const digits = priceDigits(shown.slice(-20).map((b) => b.close))
  const points: ChartPoint[] = confirmed.map((p) => ({
    index: p.index,
    price: p.price,
    label: p.kind === 'high' ? '▲ alto' : '▼ bajo',
  }))
  const nav =
    'inline-flex min-h-9 items-center gap-1 rounded-sm border border-border px-2.5 text-[12px] font-semibold hover:bg-surface disabled:opacity-40 sm:min-h-8'
  return (
    <div data-widget="pivots" className="grid gap-2">
      <p className="max-w-[68ch] text-[12.5px] leading-relaxed">
        {view.instrument_id}, velas de 15 m. Un pivote necesita{' '}
        <strong>{strength} velas de confirmación</strong> de cada lado (config del motor): avanzá y
        fijate que la marca aparece en la vela que lo confirma, nunca antes.
      </p>
      <ReplayChart bars={shown} digits={digits} height={300} points={points} />
      <p aria-live="polite" data-pivot-news className="min-h-5 text-[12.5px]">
        {now.length === 0
          ? `Vela ${cursor + 1} de ${bars.length}: ningún pivote nuevo.`
          : now
              .map(
                (p) =>
                  `Esta vela confirmó un ${p.kind === 'high' ? 'alto' : 'bajo'} de ${decimal(p.price, digits)}, marcado en una vela de antes.`,
              )
              .join(' ')}
      </p>
      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          disabled={cursor >= last}
          onClick={() => setCursor((c) => Math.min(last, c + 1))}
          className={nav}
        >
          Siguiente vela
          <ChevronRight aria-hidden="true" className="size-3.5" />
        </button>
        <button
          type="button"
          disabled={cursor >= last}
          onClick={() => setCursor((c) => Math.min(last, c + 10))}
          className={nav}
        >
          Avanzar 10
          <ChevronsRight aria-hidden="true" className="size-3.5" />
        </button>
        <button
          type="button"
          disabled={cursor === Math.min(START, last)}
          onClick={() => setCursor(Math.min(START, last))}
          className={nav}
        >
          <RotateCcw aria-hidden="true" className="size-3.5" />
          Volver al inicio
        </button>
      </div>
      <p className="text-[12px] text-muted-foreground">
        Pivotes confirmados a la vista: {confirmed.length}. Los marca el motor (capa de pivotes); la
        UI solo muestra los que ya estaban confirmados en la vela del cursor.
      </p>
    </div>
  )
}
