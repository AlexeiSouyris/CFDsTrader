/**
 * Backtest (#872): el apartado propio de las corridas de backtest, entre Inicio y Terminal. Las
 * corridas con la forma de `backtest_run.v1`, el detalle de cada una (`backtest_run_detail.v1`) y
 * las estadísticas de la última. Antes vivían en Performance (#286); se mudaron sin duplicarse.
 *
 * **No calcula nada** (CLAUDE.md §1): las métricas llegan del motor y se muestran tal cual; las
 * fracciones se pasan a % corriendo la coma en el texto (`percent`).
 *
 * Las corridas llegan del gateway (`GET /api/v1/backtest_runs`, las más nuevas primero, #292). Si
 * no responde, se ven las corridas de ejemplo de `mocks/`, marcadas así. No se inventan contratos:
 * los tipos son los de `contracts/`.
 */
import { useState } from 'react'

import { RunDetailView } from '@/components/ui/run-detail'
import { ScrollRegion } from '@/components/ui/scroll-region'
import { SortHeader } from '@/components/ui/sort-header'
import { Term } from '@/components/ui/term'
import { ToolLock } from '@/components/ui/tool-lock'
import { dateTimeUtc } from '@/lib/format'
import { instrumentName, useInstrumentNames } from '@/lib/liquidity-api'
import { useBacktestRuns, useRunDetail } from '@/lib/paper-api'
import { dayYear, numOrDash, pctOrDash, signedPct, tone } from '@/lib/run-format'
import { sortRows, useSort } from '@/lib/sort-rows'
import { cn } from '@/lib/utils'
import { BACKTEST_RUN_DETAIL, BACKTEST_RUNS, type BacktestRun } from '@/mocks'
import { BacktestReplayPanel } from '@/views/backtest-replay'
import { Card, Kpi } from '@/views/report-card'

/** Celda que, más angosto que `lg`, muestra el título de su columna arriba (la fila es una tarjeta). */
const cell =
  'py-2.5 max-lg:p-0 max-lg:before:block max-lg:before:text-[10px] max-lg:before:font-bold max-lg:before:tracking-[0.1em] max-lg:before:text-muted-foreground max-lg:before:uppercase max-lg:before:content-[attr(data-label)]'

/** Las columnas de la tabla de corridas y qué valor de la corrida ordena cada una. */
const COLUMNS = [
  { key: 'run', label: 'Corrida', value: (r: BacktestRun) => r.run_id },
  {
    key: 'instruments',
    label: 'Instrumentos',
    value: (r: BacktestRun) => r.instruments.join(', '),
  },
  { key: 'tf', label: 'TF', value: (r: BacktestRun) => r.timeframe },
  { key: 'period', label: 'Período', value: (r: BacktestRun) => r.from },
  { key: 'trades', label: 'Operaciones', value: (r: BacktestRun) => r.metrics.trades },
  { key: 'return', label: 'Retorno', value: (r: BacktestRun) => r.metrics.total_return },
  { key: 'dd', label: 'DD máx.', value: (r: BacktestRun) => r.metrics.max_drawdown },
  { key: 'sharpe', label: 'Sharpe', value: (r: BacktestRun) => r.metrics.sharpe },
  { key: 'win', label: 'Acierto', value: (r: BacktestRun) => r.metrics.win_rate },
  { key: 'kill', label: 'Kill switch', value: (r: BacktestRun) => r.metrics.kill_switch_at },
] as const
type Column = (typeof COLUMNS)[number]['key']
const NUMERIC: Column[] = ['trades', 'return', 'dd', 'sharpe', 'win', 'kill']

function RunsTable({
  runs,
  open,
  onOpen,
}: {
  runs: BacktestRun[]
  open: string | null
  onOpen: (runId: string) => void
}) {
  const th = 'py-2 pr-3 font-bold whitespace-nowrap last:pr-0'
  const names = useInstrumentNames()
  // ordenar es presentación (#581): las corridas se reordenan tal como llegan del motor
  const [sort, onSort] = useSort(NUMERIC)
  const col = COLUMNS.find((c) => c.key === sort?.key)
  const rows = sort && col ? sortRows(runs, col.value, sort.dir) : runs
  return (
    <ScrollRegion label="Corridas de backtest" className="max-lg:overflow-visible">
      <table
        aria-label="Corridas de backtest"
        className="w-full text-[12.5px] lg:min-w-[760px] max-lg:block"
      >
        <thead className="max-lg:sr-only">
          <tr className="border-b border-border text-left text-[10px] font-bold tracking-[0.1em] text-muted-foreground uppercase">
            {COLUMNS.map((c) => (
              <SortHeader
                key={c.key}
                label={c.label}
                column={c.key}
                sort={sort}
                onSort={onSort}
                right={NUMERIC.includes(c.key)}
                className={th}
              />
            ))}
          </tr>
        </thead>
        <tbody className="max-lg:grid max-lg:gap-2 sm:max-lg:grid-cols-2">
          {rows.map((r) => {
            const isOpen = open === r.run_id
            return (
              <tr
                key={r.run_id}
                data-open={isOpen || undefined}
                className={cn(
                  'border-b border-border transition-colors last:border-b-0 hover:bg-foreground/[0.03] data-open:bg-foreground/5',
                  'max-lg:grid max-lg:grid-cols-3 max-lg:gap-x-3 max-lg:gap-y-2.5 max-lg:rounded-xl max-lg:border max-lg:p-3 max-lg:last:border-b',
                )}
              >
                <td className="py-2.5 pr-3 max-lg:col-span-3 max-lg:p-0">
                  <button
                    type="button"
                    aria-expanded={isOpen}
                    aria-label={`Ver el detalle de ${r.run_id}`}
                    onClick={() => onOpen(r.run_id)}
                    className="block min-h-6 rounded-sm text-left font-semibold [overflow-wrap:anywhere] underline-offset-4 hover:underline lg:whitespace-nowrap"
                  >
                    {r.run_id}
                  </button>
                  <span className="text-[10.5px] text-muted-foreground">
                    {dateTimeUtc(r.finished_at)} ·{' '}
                    {r.costs.spread_source === 'config' ? 'spread de config' : 'spread medido'}
                  </span>
                </td>
                <td data-label="Instrumentos" className={cn(cell, 'pr-3 max-lg:col-span-2')}>
                  {r.instruments.map((id) => instrumentName(names, id)).join(', ')}
                </td>
                <td data-label="TF" className={cn(cell, 'pr-3')}>
                  {r.timeframe}
                </td>
                <td
                  data-label="Período"
                  className={cn(cell, 'pr-3 tabular-nums max-lg:col-span-3')}
                >
                  <span className="whitespace-nowrap">{dayYear(r.from)} –</span>{' '}
                  <span className="whitespace-nowrap">{dayYear(r.to)}</span>
                </td>
                <td
                  data-label="Operaciones"
                  className={cn(
                    cell,
                    'pr-3 text-right whitespace-nowrap tabular-nums max-lg:text-left',
                  )}
                >
                  {r.metrics.trades}
                </td>
                <td
                  data-label="Retorno"
                  className={cn(
                    cell,
                    'pr-3 text-right font-semibold whitespace-nowrap tabular-nums max-lg:text-left',
                    tone(r.metrics.total_return),
                  )}
                >
                  {signedPct(r.metrics.total_return)}
                </td>
                <td
                  data-label="DD máx."
                  className={cn(
                    cell,
                    'pr-3 text-right whitespace-nowrap tabular-nums max-lg:text-left',
                  )}
                >
                  {pctOrDash(r.metrics.max_drawdown, 2)}
                </td>
                <td
                  data-label="Sharpe"
                  className={cn(
                    cell,
                    'pr-3 text-right whitespace-nowrap tabular-nums max-lg:text-left',
                  )}
                >
                  {numOrDash(r.metrics.sharpe)}
                </td>
                <td
                  data-label="Acierto"
                  className={cn(
                    cell,
                    'pr-3 text-right whitespace-nowrap tabular-nums max-lg:text-left',
                  )}
                >
                  {pctOrDash(r.metrics.win_rate)}
                </td>
                <td
                  data-label="Kill switch"
                  className={cn(cell, 'text-right whitespace-nowrap tabular-nums max-lg:text-left')}
                >
                  {r.metrics.kill_switch_at ? dayYear(r.metrics.kill_switch_at) : 'no'}
                </td>
              </tr>
            )
          })}
        </tbody>
      </table>
    </ScrollRegion>
  )
}

export function BacktestView() {
  const remote = useBacktestRuns()
  const live = remote.status === 'ok'
  const runs = live ? remote.data : BACKTEST_RUNS
  const last = runs[0]
  const m = last?.metrics
  const [open, setOpen] = useState<string | null>(null)
  // con gateway, el detalle lo pide al motor; sin gateway, solo hay uno de ejemplo
  const remoteDetail = useRunDetail(live ? open : null)
  return (
    <div className="grid gap-3">
      <p className="max-w-3xl text-[13px] text-muted-foreground">
        Las corridas de <Term id="backtest">backtest</Term>: la estrategia probada sobre velas del
        pasado, con costos incluidos (spread, slippage y financiación). Son resultados del pasado
        {live ? (
          ' que guardó el motor'
        ) : (
          <>
            {' '}
            con <strong className="text-foreground">datos de ejemplo</strong> (el gateway no
            respondió)
          </>
        )}
        , no promesas: no anticipan lo que va a pasar.
      </p>

      {m && (
        <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
          <Kpi
            label="Retorno de la última corrida"
            value={<span className={tone(m.total_return)}>{signedPct(m.total_return)}</span>}
            detail={`${m.trades} operaciones, con costos`}
          />
          <Kpi
            label={<Term id="drawdown">Drawdown máximo</Term>}
            value={pctOrDash(m.max_drawdown, 2)}
            detail="de la última corrida"
          />
        </div>
      )}

      {/* backtest visual (#965): una estrategia reproducida vela por vela con velas guardadas */}
      <BacktestReplayPanel />

      <Card
        title="Corridas de backtest"
        aside={`${runs.length} ${runs.length === 1 ? 'corrida' : 'corridas'} ${live ? 'del motor' : '(ejemplo)'}`}
      >
        {/* candado de la lista (#846, lección 9.1): sin ella no se abre el detalle de una corrida */}
        <ToolLock tool="tool.backtest_runs">
          {runs.length ? (
            <RunsTable
              runs={runs}
              open={open}
              onOpen={(id) => setOpen((cur) => (cur === id ? null : id))}
            />
          ) : (
            <p className="text-[12.5px]">Todavía no hay corridas guardadas.</p>
          )}
        </ToolLock>
      </Card>

      {open && (
        <RunDetailSlot
          key={open}
          runId={open}
          live={live}
          remote={remoteDetail}
          onClose={() => setOpen(null)}
        />
      )}

      {m && (
        <Card title="Estadísticas de la última corrida" aside={last.run_id}>
          <dl className="grid grid-cols-2 gap-x-6 gap-y-4 sm:grid-cols-3">
            {(
              [
                ['Operaciones', String(m.trades)],
                ['Acierto', pctOrDash(m.win_rate)],
                ['Profit factor', numOrDash(m.profit_factor)],
                ['Sharpe', numOrDash(m.sharpe)],
                ['Sortino', numOrDash(m.sortino)],
                ['Exposición', pctOrDash(m.exposure)],
              ] as const
            ).map(([label, value]) => (
              <div key={label}>
                <dt className="text-[10.5px] font-bold tracking-[0.08em] text-muted-foreground uppercase">
                  {label}
                </dt>
                <dd className="mt-1 text-[18px] font-extrabold tracking-[-0.02em] tabular-nums">
                  {value}
                </dd>
              </div>
            ))}
          </dl>
        </Card>
      )}
    </div>
  )
}

/** El detalle de la corrida abierta: del motor, de ejemplo o el aviso de que no está. */
function RunDetailSlot({
  runId,
  live,
  remote,
  onClose,
}: {
  runId: string
  live: boolean
  remote: ReturnType<typeof useRunDetail>
  onClose: () => void
}) {
  if (!live) {
    if (BACKTEST_RUN_DETAIL.run.run_id === runId)
      return <RunDetailView detail={BACKTEST_RUN_DETAIL} example onClose={onClose} />
    return (
      <Card title="Detalle de la corrida">
        <p role="status" className="text-[12.5px]">
          Sin gateway solo hay un detalle de ejemplo (la corrida{' '}
          <code className="text-[11px]">{BACKTEST_RUN_DETAIL.run.run_id}</code>).
        </p>
      </Card>
    )
  }
  if (remote.status === 'ok') return <RunDetailView detail={remote.data} onClose={onClose} />
  return (
    <Card title="Detalle de la corrida">
      {remote.status === 'loading' ? (
        <p role="status" className="text-[12.5px]">
          Pidiendo el detalle al motor…
        </p>
      ) : (
        <p role="alert" className="text-[12.5px]">
          No se pudo leer el detalle ({remote.message}).
        </p>
      )}
    </Card>
  )
}
