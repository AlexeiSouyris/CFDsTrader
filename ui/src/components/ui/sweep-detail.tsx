/**
 * El detalle de una corrida del barrido (#1028): el motor la vuelve a correr (es determinista:
 * da lo mismo que en el stream) y manda la curva completa con la caída, las operaciones, los
 * costos, los parámetros frente a la base y las etiquetas de honestidad. Solo muestra.
 */
import { useEffect, useRef, useState } from 'react'

import { fetchSweepDetail, stat } from '@/lib/backtest-sweep'
import type { SweepDetail, SweepDetailRequest, SweepMetrics } from '@/lib/backtest-sweep-contracts'
import { dateUtc, decimal, percent, signed, signedPercent } from '@/lib/format'
import { useElementWidth } from '@/lib/use-element-width'
import { cn } from '@/lib/utils'

const REASONS: Record<string, string> = {
  stop: 'stop',
  stop_gap: 'stop (gap)',
  tp1: 'TP1',
  break_even: 'stop en la entrada',
  trailing: 'trailing',
  time: 'tiempo',
  forced: 'cierre forzado',
  planned: 'salida planificada',
  target: 'objetivo',
  end_of_data: 'fin del tramo',
}

const sign = (t: string) => (t.startsWith('-') ? 'text-down' : 'text-up')
const MAX_ROWS = 300

export function MetricsLines({ m, currency }: { m: SweepMetrics; currency: string }) {
  return (
    <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-0.5 tabular-nums">
      <dt className="text-muted-foreground">Retorno en muestra</dt>
      <dd className={sign(m.total_return)}>{signedPercent(m.total_return, 1)} %</dd>
      <dt className="text-muted-foreground">Capital final</dt>
      <dd>
        {decimal(m.final_equity, 2)} {currency}
      </dd>
      <dt className="text-muted-foreground">Caída máxima</dt>
      <dd>{percent(m.max_drawdown, 1)} %</dd>
      <dt className="text-muted-foreground">Operaciones</dt>
      <dd>
        {m.trades}
        {m.win_rate !== null && ` · ${percent(m.win_rate, 0)} % ganadoras`}
      </dd>
      <dt className="text-muted-foreground">Sharpe mensual · DSR</dt>
      <dd>
        {stat(m.sharpe_monthly)} · {stat(m.dsr)}
      </dd>
    </dl>
  )
}

/** Capital arriba y caída abajo, en SVG (ubicar puntos en pantalla es presentación). */
function DetailChart({ d, color }: { d: SweepDetail; color: string }) {
  const [ref, width] = useElementWidth<HTMLDivElement>(640, 260)
  const h = 260
  const split = 180
  const pts = d.equity.map((p) => ({
    t: Date.parse(p.at),
    e: Number(p.equity),
    dd: Number(p.drawdown),
  }))
  if (pts.length < 2) return <div ref={ref} />
  const [t0, t1] = [pts[0].t, pts[pts.length - 1].t]
  const es = pts.map((p) => p.e)
  const [lo, hi] = [Math.min(...es), Math.max(...es)]
  const pad = (hi - lo || 1) * 0.08
  const maxDd = Math.max(...pts.map((p) => p.dd), 0.01)
  const x = (t: number) => 48 + ((t - t0) / (t1 - t0 || 1)) * (width - 56)
  const y = (e: number) => 8 + (1 - (e - lo + pad) / (hi - lo + 2 * pad)) * (split - 16)
  const yd = (dd: number) => split + 8 + (dd / maxDd) * (h - split - 16)
  const line = pts.map((p) => `${x(p.t).toFixed(1)},${y(p.e).toFixed(1)}`).join(' ')
  const area = `${x(t0).toFixed(1)},${yd(0).toFixed(1)} ${pts
    .map((p) => `${x(p.t).toFixed(1)},${yd(p.dd).toFixed(1)}`)
    .join(' ')} ${x(t1).toFixed(1)},${yd(0).toFixed(1)}`
  return (
    <div ref={ref} className="w-full">
      <svg
        width={width}
        height={h}
        role="img"
        aria-label={`Capital y caída de ${d.instrument_id} · ${d.variant.label}`}
      >
        <line
          x1={48}
          x2={width - 8}
          y1={y(Number(d.initial_equity))}
          y2={y(Number(d.initial_equity))}
          stroke="var(--rule)"
          strokeDasharray="3 4"
        />
        <polyline points={line} fill="none" stroke={color} strokeWidth={1.6} />
        <polygon points={area} fill="var(--chart-down)" opacity={0.25} />
        <text x={4} y={14} className="fill-muted-foreground text-[10px]">
          {decimal(String(Math.round(hi)))}
        </text>
        <text x={4} y={split - 6} className="fill-muted-foreground text-[10px]">
          {decimal(String(Math.round(lo)))}
        </text>
        <text x={4} y={split + 18} className="fill-muted-foreground text-[10px]">
          caída
        </text>
        <text x={4} y={h - 6} className="fill-muted-foreground text-[10px]">
          −{(maxDd * 100).toFixed(1).replace('.', ',')} %
        </text>
      </svg>
    </div>
  )
}

export function SweepDetailPanel({
  request,
  color,
  onClose,
}: {
  request: SweepDetailRequest
  color: string
  onClose: () => void
}) {
  const [state, setState] = useState<
    | { status: 'loading' }
    | { status: 'error'; message: string }
    | { status: 'ok'; data: SweepDetail }
  >({ status: 'loading' })
  const box = useRef<HTMLElement>(null)

  useEffect(() => {
    const ctrl = new AbortController()
    fetchSweepDetail(request, ctrl.signal)
      .then((data) => setState({ status: 'ok', data }))
      .catch((e: unknown) => {
        if (!ctrl.signal.aborted)
          setState({ status: 'error', message: e instanceof Error ? e.message : String(e) })
      })
    box.current?.scrollIntoView?.({ block: 'nearest' })
    box.current?.focus()
    return () => ctrl.abort()
    // el padre cambia `key` del componente con cada corrida elegida
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  return (
    <section
      ref={box}
      tabIndex={-1}
      aria-label="Detalle de la corrida"
      onKeyDown={(e) => e.key === 'Escape' && onClose()}
      className="mt-4 grid gap-3 border-t border-foreground/70 pt-3 text-[12.5px] outline-none"
    >
      <header className="flex flex-wrap items-baseline justify-between gap-2">
        <h3 className="text-[13.5px] font-bold">
          <span
            className="mr-1.5 inline-block size-2.5 rounded-full"
            style={{ background: color }}
          />
          {request.instrument_id} · variante {request.variant}
          {state.status === 'ok' && ` · ${state.data.variant.label}`}
        </h3>
        <button
          type="button"
          onClick={onClose}
          className="min-h-8 rounded-sm border border-border px-2.5 text-[12px] font-semibold hover:bg-surface"
        >
          Cerrar
        </button>
      </header>
      {state.status === 'loading' && (
        <p role="status">El motor está volviendo a correr esta variante…</p>
      )}
      {state.status === 'error' && (
        <p role="alert" className="text-down">
          No se pudo traer el detalle: {state.message}
        </p>
      )}
      {state.status === 'ok' && <Body d={state.data} color={color} />}
    </section>
  )
}

function Body({ d, color }: { d: SweepDetail; color: string }) {
  const c = d.costs
  const rejected = Object.entries(d.rejected)
  return (
    <>
      <p className="text-signal">
        {d.selection_bias_label}. Sharpe deflactado con N = {d.dsr_trials}.
      </p>
      <p className="text-muted-foreground">
        {dateUtc(d.from)} a {dateUtc(d.to)} (el fuera de muestra empieza el{' '}
        {dateUtc(d.holdout_start)}; no se usa). Capital inicial {decimal(d.initial_equity)}{' '}
        {d.account_currency}.
      </p>
      <DetailChart d={d} color={color} />
      <div className="grid gap-4 md:grid-cols-3">
        <div>
          <h4 className="mb-1 font-semibold">Métricas en muestra</h4>
          <MetricsLines m={d.metrics} currency={d.account_currency} />
        </div>
        <div>
          <h4 className="mb-1 font-semibold">Parámetros frente a la base</h4>
          <table className="w-full tabular-nums">
            <tbody>
              {d.variant.params.map((p) => (
                <tr key={p.key} className={cn(p.value !== p.base && 'font-semibold')}>
                  <td className="pr-2 text-muted-foreground">{p.key}</td>
                  <td className="pr-2">{p.base}</td>
                  <td>{p.value !== p.base ? `→ ${p.value}` : 'igual'}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <div>
          <h4 className="mb-1 font-semibold">Costos (moneda del instrumento)</h4>
          <dl className="grid grid-cols-[auto_1fr] gap-x-3 tabular-nums">
            <dt className="text-muted-foreground">Spread + slippage</dt>
            <dd>{signed(c.spread_slippage, 2)}</dd>
            <dt className="text-muted-foreground">Comisión</dt>
            <dd>{decimal(c.commission, 2)}</dd>
            <dt className="text-muted-foreground">Financiación (swap)</dt>
            <dd>{signed(c.funding, 2)}</dd>
            <dt className="font-semibold">Total</dt>
            <dd className="font-semibold">{signed(c.total, 2)}</dd>
          </dl>
          {rejected.length > 0 && (
            <p className="mt-2 text-muted-foreground">
              Señales no operadas: {rejected.map(([r, n]) => `${r} ${n}`).join(' · ')}
            </p>
          )}
        </div>
      </div>
      <div className="max-h-72 overflow-auto">
        <table className="w-full text-left text-[12px] tabular-nums">
          <caption className="mb-1 text-left font-semibold">
            Operaciones ({d.trades.length}
            {d.trades.length > MAX_ROWS && `, se muestran las primeras ${MAX_ROWS}`})
          </caption>
          <thead className="sticky top-0 bg-card text-muted-foreground">
            <tr>
              <th className="py-1 pr-2 font-medium">Entrada</th>
              <th className="py-1 pr-2 font-medium">Lado</th>
              <th className="py-1 pr-2 font-medium">Salida</th>
              <th className="py-1 pr-2 text-right font-medium">Neto</th>
              <th className="py-1 pr-2 text-right font-medium">R</th>
              <th className="py-1 text-right font-medium">Costos</th>
            </tr>
          </thead>
          <tbody>
            {d.trades.slice(0, MAX_ROWS).map((t) => (
              <tr key={t.id} className="border-t border-border">
                <td className="py-1 pr-2">{dateUtc(t.entry_at)}</td>
                <td className="py-1 pr-2">{t.side === 'long' ? 'largo' : 'corto'}</td>
                <td className="py-1 pr-2">{REASONS[t.exit_reason] ?? t.exit_reason}</td>
                <td className={cn('py-1 pr-2 text-right', sign(t.net_pnl_account))}>
                  {signed(t.net_pnl_account, 2)}
                </td>
                <td className="py-1 pr-2 text-right">
                  {t.r_multiple ? signed(t.r_multiple, 2) : '—'}
                </td>
                <td className="py-1 text-right">{signed(t.costs.total, 2)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <ul className="grid gap-0.5 text-[11.5px] text-muted-foreground">
        {d.notes.map((n) => (
          <li key={n}>{n}</li>
        ))}
      </ul>
    </>
  )
}
