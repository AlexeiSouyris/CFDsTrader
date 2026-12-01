/**
 * Barrido de variantes (#1028): se carga una estrategia (la del motor o la que mandó el
 * Laboratorio) y el motor corre muchas variantes con pequeños ajustes de sus parámetros, en
 * varios mercados a la vez, sobre el período de investigación. Cada curva de capital aparece
 * cuando el motor la termina; no hay nada que reproducir. Pasar el mouse resalta una curva y
 * muestra sus números; tocarla (o su fila) abre el detalle.
 *
 * **No calcula nada** (CLAUDE.md §1): todo llega en `backtest_sweep.v1`. La mejor curva se rotula
 * con la etiqueta del motor: «mejor de N variantes en muestra — sesgo de selección, no es una
 * predicción».
 */
import { useEffect, useMemo, useReducer, useState } from 'react'

import { Segmented } from '@/components/ui/segmented'
import { SweepChart, type SweepLine } from '@/components/ui/sweep-chart'
import { MetricsLines, SweepDetailPanel } from '@/components/ui/sweep-detail'
import { replaySpec } from '@/lib/backtest-replay-api'
import type { ReplayStrategyChoice } from '@/lib/backtest-replay-contracts'
import {
  EMPTY_SWEEP,
  applySweep,
  ranks,
  runKey,
  stat,
  streamSweep,
  useSweepOptions,
  type SweepState,
} from '@/lib/backtest-sweep'
import type { SweepMessage, VariantDef } from '@/lib/backtest-sweep-contracts'
import { percent, signedPercent } from '@/lib/format'
import { instrumentLabel, useInstrumentNames } from '@/lib/liquidity-api'
import { cn } from '@/lib/utils'
import { Card } from '@/views/report-card'

const PALETTE = ['--chart-accent', '--chart-signal', '--chart-mark', '--chart-ema', '--chart-atr']
const FALLBACK = ['#9fb4ff', '#e3b25b', '#6fd0e4', '#c49bff', '#e58fb4']

const button =
  'min-h-9 rounded-sm border border-border px-3 text-[12.5px] font-semibold hover:border-rule hover:bg-surface disabled:opacity-60'

const sign = (t: string) => (t.startsWith('-') ? 'text-down' : 'text-up')

type Choice = 'engine' | 'lab'

type Action =
  SweepMessage | { type: 'reset' } | { type: 'end' } | { type: 'failure'; message: string }
type Run = { sweep: SweepState; failure: string | null; ended: boolean }

const FRESH: Run = { sweep: EMPTY_SWEEP, failure: null, ended: false }

function reducer(r: Run, a: Action): Run {
  if (a.type === 'reset') return FRESH
  if (a.type === 'end') return { ...r, ended: true }
  if (a.type === 'failure') return { ...r, failure: a.message, ended: true }
  return { ...r, sweep: applySweep(r.sweep, a), ended: r.ended || a.type === 'done' }
}

export function BacktestSweepPanel() {
  const options = useSweepOptions()
  const names = useInstrumentNames()
  const [spec] = useState(replaySpec)
  const [choice, setChoice] = useState<Choice | null>(spec ? 'lab' : null)
  const [markets, setMarkets] = useState<string[] | null>(null)
  const [log, setLog] = useState<'lin' | 'log'>('lin')
  const [run, dispatch] = useReducer(reducer, FRESH)
  const [selected, setSelected] = useState<string | null>(null)
  const [copied, setCopied] = useState(false)
  const equity = '10000'

  const state = run.sweep
  const failure = run.failure
  const opts = options.status === 'ok' ? options.data : null
  const chosenMarkets = useMemo(() => markets ?? opts?.default_markets ?? [], [markets, opts])
  const strategy: ReplayStrategyChoice | null =
    choice === 'engine'
      ? { kind: 'engine', id: 'confluence' }
      : choice === 'lab' && spec
        ? { kind: 'lab', spec }
        : null
  const running = strategy !== null && !run.ended

  /** Elegir otra estrategia o mercados empieza un barrido nuevo. */
  const restart = (c: Choice | null, m: string[] | null) => {
    dispatch({ type: 'reset' })
    setSelected(null)
    setCopied(false)
    setChoice(c)
    setMarkets(m)
  }

  // Cargar la estrategia (o cambiar los mercados) arranca el barrido: no hay botón de play. Los
  // mensajes llegan del gateway y se juntan a medida que llegan.
  const marketsKey = chosenMarkets.join(',')
  useEffect(() => {
    if (!opts || !strategy) return
    const ctrl = new AbortController()
    streamSweep(
      { strategy, markets: marketsKey.split(','), initial_equity: equity },
      dispatch,
      ctrl.signal,
    )
      .then(() => {
        if (!ctrl.signal.aborted) dispatch({ type: 'end' })
      })
      .catch((e: unknown) => {
        if (!ctrl.signal.aborted)
          dispatch({ type: 'failure', message: e instanceof Error ? e.message : String(e) })
      })
    return () => ctrl.abort()
    // `strategy` se deriva de `choice` y `spec`
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [opts, choice, marketsKey])

  const colors = useMemo(() => {
    const el = typeof document !== 'undefined' ? document.documentElement : null
    const out: Record<string, string> = {}
    chosenMarkets.forEach((m, i) => {
      const v = el
        ? getComputedStyle(el)
            .getPropertyValue(PALETTE[i % PALETTE.length])
            .trim()
        : ''
      out[m] = v || FALLBACK[i % FALLBACK.length]
    })
    return out
  }, [chosenMarkets])

  const rank = useMemo(() => ranks(state), [state])
  const variants = useMemo(() => {
    const out: Record<number, VariantDef> = {}
    for (const v of state.start?.variants ?? []) out[v.id] = v
    return out
  }, [state.start])
  const lines: SweepLine[] = useMemo(
    () =>
      Object.entries(state.curves).map(([key, pts]) => {
        const [market, v] = key.split('#')
        return {
          key,
          market,
          base: variants[Number(v)]?.base ?? false,
          rank: rank[key],
          points: pts.map((p) => ({ t: Date.parse(p.at), y: Number(p.equity) })),
        }
      }),
    [state.curves, variants, rank],
  )
  const ms = Object.values(state.markets)
  const domain: [number, number] | null = ms.length
    ? [Math.min(...ms.map((m) => Date.parse(m.from))), Math.max(...ms.map((m) => Date.parse(m.to)))]
    : null
  const done = Object.keys(state.metrics).length + Object.keys(state.skipped).length
  const planned = state.start?.n_planned ?? 0
  const currency = state.start?.account_currency ?? ''
  const label = (key: string) => {
    const [market, v] = key.split('#')
    return { market, def: variants[Number(v)] }
  }
  const tooltip = (key: string) => {
    const { market, def } = label(key)
    const m = state.metrics[key]
    return (
      <div className="grid gap-1.5">
        <p className="font-semibold">
          <span
            className="mr-1.5 inline-block size-2 rounded-full"
            style={{ background: colors[market] }}
          />
          {instrumentLabel(names, market)} · {def?.label ?? `variante ${key}`}
          {rank[key] && <span className="text-muted-foreground"> · puesto {rank[key]}</span>}
        </p>
        {m ? <MetricsLines m={m} currency={currency} /> : <p>Calculando…</p>}
        <p className="text-muted-foreground">Tocá la curva para ver el detalle.</p>
      </div>
    )
  }
  // la tabla: el orden del motor al terminar; mientras corre, el de llegada
  const rows = state.summary
    ? state.summary.ranking.map((r) => runKey(r.instrument_id, r.variant))
    : state.order
  const best = state.summary?.best

  if (options.status !== 'ok')
    return (
      <Card title="Barrido de variantes">
        <p role={options.status === 'error' ? 'alert' : 'status'} className="text-[12.5px]">
          {options.status === 'loading'
            ? 'Pidiendo al motor los mercados y el período de investigación…'
            : `El barrido de variantes necesita el gateway (${options.message}).`}
        </p>
      </Card>
    )
  const o = options.data
  const toggle = (id: string) => {
    const now = chosenMarkets.includes(id)
      ? chosenMarkets.filter((m) => m !== id)
      : [...chosenMarkets, id]
    if (now.length === 0 || now.length > o.max_markets) return
    restart(choice, now)
  }

  return (
    <Card
      title="Barrido de variantes"
      aside={`${o.source_label} · ${o.period_days} días antes del fuera de muestra`}
    >
      <p className="mb-3 max-w-3xl text-[12.5px] text-muted-foreground">
        Cargá una estrategia y el motor la corre con pequeños ajustes de sus parámetros (hasta{' '}
        {o.max_variants} variantes) en varios mercados a la vez, con riesgo y costos completos. Cada
        línea es una corrida y aparece cuando el motor la termina. Son resultados del pasado y en
        muestra: describen, no anticipan.
      </p>
      <div className="mb-3 flex flex-wrap items-end gap-3">
        <label className="grid gap-1 text-[11.5px] font-semibold">
          Estrategia
          <select
            className="min-h-9 rounded-sm border border-border bg-card px-2 text-[12.5px] font-normal"
            value={choice ?? ''}
            onChange={(e) => restart((e.target.value || null) as Choice | null, markets)}
          >
            <option value="">Elegí una estrategia…</option>
            <option value="engine">Confluencia del motor (spec §6)</option>
            {spec && (
              <option value="lab">
                La del Laboratorio ({spec.entry.map((b) => b.type).join(' + ')})
              </option>
            )}
          </select>
        </label>
        <fieldset className="grid gap-1 text-[11.5px] font-semibold">
          <legend className="mb-1">Mercados (hasta {o.max_markets})</legend>
          <div className="flex flex-wrap gap-1.5">
            {o.instruments.map((i) => {
              const on = chosenMarkets.includes(i.instrument_id)
              return (
                <button
                  key={i.instrument_id}
                  type="button"
                  aria-pressed={on}
                  onClick={() => toggle(i.instrument_id)}
                  className={cn(
                    button,
                    'min-h-8 px-2.5 font-medium',
                    on && 'border-rule bg-surface',
                  )}
                >
                  {on && (
                    <span
                      className="mr-1.5 inline-block size-2 rounded-full"
                      style={{ background: colors[i.instrument_id] }}
                    />
                  )}
                  {instrumentLabel(names, i.instrument_id)}
                </button>
              )
            })}
          </div>
        </fieldset>
        <Segmented
          label="Escala del capital"
          value={log}
          onChange={(v) => setLog(v === 'log' ? 'log' : 'lin')}
          options={['lin', 'log']}
          format={(v) => (v === 'log' ? 'Logarítmica' : 'Lineal')}
        />
      </div>

      {!strategy && (
        <p className="text-[12.5px] text-muted-foreground">
          Elegí una estrategia para empezar. Desde el Laboratorio también podés mandar la tuya.
        </p>
      )}
      {failure && (
        <p role="alert" className="text-[12.5px] text-down">
          El barrido no pudo correr: {failure}
        </p>
      )}
      {state.error && (
        <p role="alert" className="text-[12.5px] text-down">
          {state.error}
        </p>
      )}

      {strategy && (
        <>
          <p role="status" className="mb-2 text-[12px] text-muted-foreground tabular-nums">
            {!state.start
              ? 'El motor está armando las variantes…'
              : running && !state.summary
                ? `${done} de ${planned} corridas · el motor sigue calculando`
                : `${state.summary?.n_tried ?? done} corridas terminadas de ${planned}`}
            {Object.entries(state.marketErrors).map(([m, msg]) => (
              <span key={m} className="ml-2 text-down">
                · {m}: {msg}
              </span>
            ))}
          </p>
          <SweepChart
            lines={lines}
            domain={domain}
            baseline={state.start ? Number(state.start.initial_equity) : null}
            colors={colors}
            log={log === 'log'}
            selected={selected}
            onSelect={setSelected}
            tooltip={tooltip}
            label={`Curvas de capital de ${lines.length} corridas del barrido`}
          />
          {best && state.summary && (
            <div className="mt-3 grid gap-1 rounded-sm border border-border p-3 text-[12.5px]">
              <p className="font-semibold">
                Mejor curva: {instrumentLabel(names, best.instrument_id)} ·{' '}
                {variants[best.variant]?.label} ·{' '}
                <span className={sign(best.total_return)}>
                  {signedPercent(best.total_return, 1)} %
                </span>{' '}
                · DSR {stat(best.dsr)}
              </p>
              <p className="text-signal">{best.label}.</p>
              {state.summary.returns && (
                <p className="text-muted-foreground tabular-nums">
                  Retorno de todas las corridas: mediana{' '}
                  {signedPercent(state.summary.returns.median, 1)} %, de{' '}
                  {signedPercent(state.summary.returns.min, 1)} % a{' '}
                  {signedPercent(state.summary.returns.max, 1)} %. Sharpe deflactado con N ={' '}
                  {state.summary.dsr_trials} (el del proyecto más estas corridas).
                </p>
              )}
              <button
                type="button"
                className={cn(button, 'mt-1 w-max')}
                onClick={() => {
                  void navigator.clipboard
                    ?.writeText(state.summary?.registry_row ?? '')
                    .then(() => setCopied(true))
                }}
              >
                {copied ? 'Fila copiada' : 'Copiar fila para el registro'}
              </button>
            </div>
          )}
          {rows.length > 0 && (
            <div className="mt-3 max-h-72 overflow-auto">
              <table className="w-full text-left text-[12px] tabular-nums">
                <thead className="sticky top-0 bg-card text-muted-foreground">
                  <tr>
                    <th className="py-1 pr-2 font-medium">#</th>
                    <th className="py-1 pr-2 font-medium">Mercado · variante</th>
                    <th className="py-1 pr-2 text-right font-medium">Retorno</th>
                    <th className="py-1 pr-2 text-right font-medium">Caída máx.</th>
                    <th className="py-1 pr-2 text-right font-medium">Oper.</th>
                    <th className="py-1 text-right font-medium">DSR</th>
                  </tr>
                </thead>
                <tbody>
                  {rows.map((key) => {
                    const m = state.metrics[key]
                    const { market, def } = label(key)
                    if (!m) return null
                    return (
                      <tr
                        key={key}
                        className={cn('border-t border-border', selected === key && 'bg-surface')}
                      >
                        <td className="py-1 pr-2 text-muted-foreground">{rank[key] ?? '·'}</td>
                        <td className="py-1 pr-2">
                          <button
                            type="button"
                            className="text-left hover:underline"
                            onClick={() => setSelected(key)}
                          >
                            <span
                              className="mr-1.5 inline-block size-2 rounded-full"
                              style={{ background: colors[market] }}
                            />
                            {market} · {def?.label}
                          </button>
                        </td>
                        <td className={cn('py-1 pr-2 text-right', sign(m.total_return))}>
                          {signedPercent(m.total_return, 1)} %
                        </td>
                        <td className="py-1 pr-2 text-right">{percent(m.max_drawdown, 1)} %</td>
                        <td className="py-1 pr-2 text-right">{m.trades}</td>
                        <td className="py-1 text-right">{stat(m.dsr)}</td>
                      </tr>
                    )
                  })}
                </tbody>
              </table>
            </div>
          )}
          {state.start && (
            <ul className="mt-3 grid gap-0.5 text-[11.5px] text-muted-foreground">
              {state.start.notes.map((n) => (
                <li key={n}>{n}</li>
              ))}
            </ul>
          )}
        </>
      )}
      {selected && strategy && (
        <SweepDetailPanel
          key={selected}
          request={{
            strategy,
            markets: chosenMarkets,
            initial_equity: equity,
            instrument_id: label(selected).market,
            variant: Number(selected.split('#')[1]),
          }}
          color={colors[label(selected).market]}
          onClose={() => setSelected(null)}
        />
      )}
    </Card>
  )
}
