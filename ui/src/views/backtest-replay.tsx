/**
 * Backtest visual (#965): se elige una estrategia (la del motor o la que mandó el Laboratorio),
 * un instrumento y un tramo del período de investigación; el motor corre el backtest sobre las
 * velas guardadas y el gráfico lo reproduce vela por vela: las líneas de los indicadores crecen,
 * aparecen las entradas y salidas, el stop y el objetivo mientras la operación está abierta, y la
 * curva del capital realizado abajo.
 *
 * **No calcula nada** (CLAUDE.md §1): muestra la línea de tiempo del motor
 * (`backtest_replay.v1`) recortada a la vela del cursor, nunca una posterior (`frame`). Con
 * `prefers-reduced-motion`, sin reproducción automática: paso a paso.
 */
import { useState, type FormEvent, type KeyboardEvent } from 'react'

import { ReplayChart, type ChartLine, type ChartPoint } from '@/components/ui/replay-chart'
import { Segmented } from '@/components/ui/segmented'
import { useElementWidth } from '@/lib/use-element-width'
import { SPEEDS, frame, nextTrade, prevTrade, usePlayer, type Frame } from '@/lib/backtest-player'
import { replaySpec, runReplay, useReplayOptions } from '@/lib/backtest-replay-api'
import type { BacktestReplay, ExitReason, ReplayTrade } from '@/lib/backtest-replay-contracts'
import { decimal, priceDigits } from '@/lib/format'
import { instrumentLabel, instrumentName, useInstrumentNames } from '@/lib/liquidity-api'
import type { ReplayBar } from '@/lib/replay-contracts'
import { cn } from '@/lib/utils'
import { Card } from '@/views/report-card'

const button =
  'min-h-9 rounded-sm border border-border px-3 text-[12.5px] font-semibold hover:border-rule hover:bg-surface disabled:opacity-60'
const field = 'grid gap-1 text-[11.5px] font-semibold'
const input = 'min-h-9 rounded-sm border border-border bg-card px-2 text-[12.5px] font-normal'

const REASONS: Record<ExitReason, string> = {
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

const day = (utc: string) => utc.slice(0, 10)
/** «AAAA-MM-DD» un número de días antes (para proponer un tramo; no es un cálculo de trading). */
const daysBefore = (date: string, n: number) =>
  new Date(Date.parse(`${date}T00:00:00Z`) - n * 86_400_000).toISOString().slice(0, 10)

const sideText = (s: ReplayTrade['side']) => (s === 'long' ? 'largo' : 'corto')
const signed = (t: string) => (t.startsWith('-') ? 'text-down' : 'text-up')

type Form = {
  strategy: 'engine' | 'lab'
  instrument: string
  from: string
  to: string
  equity: string
}

export function BacktestReplayPanel() {
  const options = useReplayOptions()
  const names = useInstrumentNames()
  const [spec] = useState(replaySpec)
  const [draft, setDraft] = useState<Form | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [data, setData] = useState<BacktestReplay | null>(null)
  const [runs, setRuns] = useState(0)

  if (options.status !== 'ok')
    return (
      <Card title="Backtest visual: vela por vela">
        <p role={options.status === 'error' ? 'alert' : 'status'} className="text-[12.5px]">
          {options.status === 'loading'
            ? 'Pidiendo al motor los instrumentos y el período de investigación…'
            : `El backtest visual necesita el gateway (${options.message}).`}
        </p>
      </Card>
    )
  const opts = options.data
  const instruments = opts.instruments
  const initial = (): Form => {
    const lab = spec !== null
    const id =
      (lab &&
        instruments.find((i) => i.instrument_id === spec.market.instrument_id)?.instrument_id) ||
      instruments[0]?.instrument_id ||
      ''
    const holdout = instruments.find((i) => i.instrument_id === id)?.holdout_start
    const to = holdout ? day(holdout) : ''
    return {
      strategy: lab ? 'lab' : 'engine',
      instrument: id,
      to,
      from: to ? daysBefore(to, 30) : '',
      equity: '10000',
    }
  }
  const form = draft ?? initial()
  const set = (patch: Partial<Form>) => setDraft({ ...form, ...patch })
  const lab = form.strategy === 'lab' && spec !== null
  const chosen = instruments.find((i) => i.instrument_id === form.instrument)
  const timeframe = lab ? spec.market.timeframe : '15m'

  async function submit(e: FormEvent) {
    e.preventDefault()
    setBusy(true)
    setError(null)
    try {
      const strategy =
        lab && spec
          ? { kind: 'lab' as const, spec }
          : { kind: 'engine' as const, id: 'confluence' as const }
      setData(
        await runReplay({
          strategy,
          instrument_id: form.instrument,
          timeframe,
          from: `${form.from}T00:00:00Z`,
          to: `${form.to}T00:00:00Z`,
          initial_equity: form.equity,
        }),
      )
      setRuns((n) => n + 1)
    } catch (err) {
      setData(null)
      setError(err instanceof Error ? err.message : String(err))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Card title="Backtest visual: vela por vela" aside={opts.source_label}>
      <form onSubmit={submit} aria-label="Backtest visual" className="grid min-w-0 gap-3">
        <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-6">
          <label className={cn(field, 'col-span-2')}>
            Estrategia
            <select
              className={input}
              value={form.strategy}
              onChange={(e) => {
                const next = e.target.value as Form['strategy']
                const id = next === 'lab' && spec ? spec.market.instrument_id : form.instrument
                set({ strategy: next, instrument: id })
              }}
            >
              {opts.strategies.map((s) => (
                <option key={s.id} value="engine">
                  {s.label}
                </option>
              ))}
              {spec && (
                <option value="lab">
                  Del Laboratorio: {spec.entry.map((b) => b.type).join(' + ')} (
                  {spec.market.timeframe})
                </option>
              )}
            </select>
          </label>
          <label className={field}>
            Instrumento
            <select
              className={input}
              value={form.instrument}
              disabled={lab}
              onChange={(e) => set({ instrument: e.target.value })}
            >
              {instruments.map((i) => (
                <option key={i.instrument_id} value={i.instrument_id}>
                  {instrumentName(names, i.instrument_id)}
                </option>
              ))}
            </select>
          </label>
          <label className={field}>
            Timeframe
            <input className={input} value={timeframe} readOnly aria-readonly />
          </label>
          <label className={field}>
            Desde
            <input
              type="date"
              className={input}
              required
              value={form.from}
              min={chosen ? day(chosen.first_candle) : undefined}
              max={chosen ? day(chosen.holdout_start) : undefined}
              onChange={(e) => set({ from: e.target.value })}
            />
          </label>
          <label className={field}>
            Hasta (excluido)
            <input
              type="date"
              className={input}
              required
              value={form.to}
              min={chosen ? day(chosen.first_candle) : undefined}
              max={chosen ? day(chosen.holdout_start) : undefined}
              onChange={(e) => set({ to: e.target.value })}
            />
          </label>
        </div>
        <div className="flex flex-wrap items-end gap-3">
          <label className={field}>
            Capital hipotético inicial
            <input
              className={cn(input, 'w-32')}
              inputMode="decimal"
              value={form.equity}
              onChange={(e) => set({ equity: e.target.value })}
            />
          </label>
          <button type="submit" className={button} disabled={busy || !form.instrument}>
            {busy ? 'El motor está corriendo el backtest…' : 'Correr el backtest'}
          </button>
        </div>
        <p className="text-[11.5px] text-muted-foreground">
          Solo el período de investigación
          {chosen && (
            <>
              {' '}
              de {instrumentLabel(names, chosen.instrument_id)}: hasta el{' '}
              {day(chosen.holdout_start)} (desde ahí, el fuera de muestra no se toca)
            </>
          )}
          ; como mucho {opts.max_days} días por tramo. Costos incluidos. Resultados del pasado, no
          promesas.
        </p>
        {error && (
          <p role="alert" className="text-[12.5px]">
            {error}
          </p>
        )}
      </form>
      {data && <Player key={runs} data={data} />}
    </Card>
  )
}

function Player({ data }: { data: BacktestReplay }) {
  const total = data.candles.length
  const p = usePlayer(total)
  const f = frame(data, p.cursor)
  const digits = priceDigits(data.candles.slice(0, 64).flatMap((c) => [c.open, c.close]))
  const days: number[] = []
  data.candles.forEach((c, i) => {
    days.push(i === 0 ? 1 : days[i - 1] + (day(c.start) === day(data.candles[i - 1].start) ? 0 : 1))
  })
  const bars: ReplayBar[] = f.candles.map((c, i) => ({
    index: i,
    day: days[i],
    time: c.start.slice(11, 16),
    open: c.open,
    high: c.high,
    low: c.low,
    close: c.close,
  }))
  const label = (b: ReplayBar) => `${day(data.candles[b.index].start)} ${b.time}`
  const dayLabel = (b: ReplayBar) => day(data.candles[b.index].start).slice(5)
  const now = data.candles[f.cursor]
  const next = nextTrade(data.trades, f.cursor)
  const prev = prevTrade(data.trades, f.cursor)
  const atEnd = f.cursor === total - 1
  const onKey = (e: KeyboardEvent) => {
    if (e.key === 'ArrowRight') p.step(1)
    else if (e.key === 'ArrowLeft') p.step(-1)
    else if (e.key === ' ' && p.canPlay) (p.playing ? p.pause : p.play)()
    else return
    e.preventDefault()
  }
  return (
    <div
      className="mt-3 grid min-w-0 grid-cols-[minmax(0,1fr)] gap-3"
      role="region"
      aria-label="Reproducción del backtest"
      tabIndex={0}
      onKeyDown={onKey}
    >
      <ReplayChart
        bars={bars}
        digits={digits}
        series={f.lines}
        bands={bandsOf(f)}
        lines={linesOf(f)}
        points={pointsOf(f)}
        label={label}
        dayLabel={dayLabel}
      />
      <Legend data={data} />
      <div
        role="toolbar"
        aria-label="Controles de la reproducción"
        className="flex flex-wrap items-center gap-2"
      >
        <button
          type="button"
          className={button}
          disabled={prev === null}
          onClick={() => prev !== null && p.go(prev)}
        >
          ⏮ Operación anterior
        </button>
        <button
          type="button"
          className={button}
          disabled={f.cursor === 0}
          onClick={() => p.step(-1)}
        >
          ◀ Vela
        </button>
        {p.canPlay && (
          <button type="button" className={button} onClick={p.playing ? p.pause : p.play}>
            {p.playing ? 'Pausa' : atEnd ? 'Repetir' : 'Reproducir'}
          </button>
        )}
        <button type="button" className={button} disabled={atEnd} onClick={() => p.step(1)}>
          Vela ▶
        </button>
        <button
          type="button"
          className={button}
          disabled={next === null}
          onClick={() => next !== null && p.go(next)}
        >
          Operación siguiente ⏭
        </button>
        {p.canPlay && (
          <Segmented
            label="Velocidad"
            options={SPEEDS.map(String)}
            value={String(p.speed)}
            onChange={(v) => p.setSpeed(Number(v) as (typeof SPEEDS)[number])}
            format={(o) => `${o} velas/s`}
          />
        )}
      </div>
      {!p.canPlay && (
        <p className="text-[11.5px] text-muted-foreground">
          Movimiento reducido: sin reproducción automática. Avanzá de a una vela (flechas del
          teclado) o de operación en operación.
        </p>
      )}
      <label className="grid gap-1 text-[11.5px] font-semibold">
        Vela {f.cursor + 1} de {total} · {now.start.slice(0, 16).replace('T', ' ')} UTC
        <input
          type="range"
          min={0}
          max={total - 1}
          value={f.cursor}
          onChange={(e) => p.go(Number(e.target.value))}
        />
      </label>
      <Equity data={data} f={f} />
      <Trades f={f} digits={digits} currency={data.account_currency} onPick={p.go} />
      <ul className="grid gap-1 text-[11.5px] text-muted-foreground">
        {data.notes.map((n) => (
          <li key={n}>{n}</li>
        ))}
        {atEnd && Object.keys(data.rejected).length > 0 && (
          <li>
            Señales que no se operaron:{' '}
            {Object.entries(data.rejected)
              .map(([k, n]) => `${k} ${n}`)
              .join(', ')}
            .
          </li>
        )}
      </ul>
    </div>
  )
}

const bandsOf = (f: Frame) =>
  (f.bands[0]?.values ?? []).flatMap((tone, index) => (tone ? [{ index, tone }] : []))

/** Stop, objetivo y entrada de la operación abierta: los que puso el motor hasta esta vela. */
function linesOf(f: Frame): ChartLine[] {
  if (!f.open) return []
  const t = f.open.trade
  const out: ChartLine[] = [
    { price: t.entry_price, label: `entrada ${sideText(t.side)}`, tone: 'mark' },
    { price: f.open.stop, label: 'stop', tone: 'order' },
  ]
  if (t.target) out.push({ price: t.target, label: 'objetivo', tone: 'order' })
  return out
}

function pointsOf(f: Frame): ChartPoint[] {
  return f.events.flatMap((e): ChartPoint[] => {
    if (e.kind === 'entry')
      return [{ index: e.index, price: e.price, label: e.side === 'long' ? '▲' : '▼' }]
    if (e.kind === 'exit')
      return [{ index: e.index, price: e.price, label: e.reason ? REASONS[e.reason] : 'salida' }]
    return []
  })
}

function Legend({ data }: { data: BacktestReplay }) {
  return (
    <p className="text-[11.5px] text-muted-foreground">
      {data.strategy.label}
      {data.lines.length > 0 && <> · líneas: {data.lines.map((l) => l.label).join(', ')}</>}
      {data.bands.length > 0 && <> · fondo: {data.bands[0].label}</>} · ▲ entrada larga, ▼ corta; la
      etiqueta de cada salida dice por qué salió.
    </p>
  )
}

/** El capital realizado que mandó el motor, hasta la vela del cursor. */
function Equity({ data, f }: { data: BacktestReplay; f: Frame }) {
  const [ref, width] = useElementWidth<HTMLDivElement>(720, 260)
  const h = 90
  // la escala, solo con lo ya visto (el capital de velas posteriores no se insinúa)
  const seen = [Number(data.initial_equity), ...f.equity.map(Number)]
  const lo = Math.min(...seen)
  const hi = Math.max(...seen)
  const span = hi - lo || 1
  const n = data.equity.length
  const x = (i: number) => (n === 1 ? 0 : (i / (n - 1)) * (width - 2) + 1)
  const y = (v: number) => 4 + (1 - (v - lo) / span) * (h - 8)
  const path = f.equity
    .map((v, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)},${y(Number(v)).toFixed(1)}`)
    .join('')
  const current = f.equity.at(-1) ?? data.initial_equity
  return (
    <figure className="grid gap-1" ref={ref}>
      <figcaption className="text-[11.5px] font-semibold">
        Capital realizado: {decimal(current, 2)} {data.account_currency}{' '}
        <span className="font-normal text-muted-foreground">
          (inicial {decimal(data.initial_equity, 2)}; con costos)
        </span>
      </figcaption>
      <svg
        width={width}
        height={h}
        role="img"
        aria-label={`Capital realizado hasta la vela ${f.cursor + 1}: ${decimal(current, 2)} ${data.account_currency}.`}
        className="block border border-border bg-card"
      >
        <line
          x1={0}
          x2={width}
          y1={y(Number(data.initial_equity))}
          y2={y(Number(data.initial_equity))}
          stroke="var(--chart-grid)"
          strokeDasharray="4 4"
        />
        <path
          d={path}
          fill="none"
          stroke="var(--chart-line)"
          strokeWidth={1.6}
          data-curve="equity"
        />
      </svg>
    </figure>
  )
}

/** Las operaciones que ya empezaron (señal en la vela del cursor o antes), nunca las de después. */
function Trades({
  f,
  digits,
  currency,
  onPick,
}: {
  f: Frame
  digits: number
  currency: string
  onPick: (index: number) => void
}) {
  const started = f.events.filter((e) => e.kind === 'signal').map((e) => e.trade)
  const closed = new Map(f.closed.map((t) => [t.id, t]))
  const rows = [...closed.values()]
  if (f.open && !closed.has(f.open.trade.id)) rows.push(f.open.trade)
  const pending = started.filter((id) => !rows.some((t) => t.id === id))
  if (rows.length === 0 && pending.length === 0)
    return <p className="text-[12.5px] text-muted-foreground">Todavía no hubo operaciones.</p>
  const th = 'py-1.5 pr-3 text-left font-bold whitespace-nowrap'
  return (
    <div className="overflow-x-auto">
      <table
        aria-label="Operaciones de la reproducción"
        className="w-full text-[12px] tabular-nums"
      >
        <thead>
          <tr className="border-b border-border text-[10px] tracking-[0.1em] text-muted-foreground uppercase">
            <th className={th}>#</th>
            <th className={th}>Lado</th>
            <th className={th}>Entrada</th>
            <th className={th}>Salida</th>
            <th className={th}>Costos</th>
            <th className={th}>Neto ({currency})</th>
            <th className={th}>R</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((t) => {
            const done = closed.has(t.id)
            return (
              <tr key={t.id} className="border-b border-border last:border-b-0">
                <td className="py-1.5 pr-3">
                  <button
                    type="button"
                    className="underline-offset-4 hover:underline"
                    aria-label={`Ir a la señal de la operación ${t.id + 1}`}
                    onClick={() => onPick(t.signal_index)}
                  >
                    {t.id + 1}
                  </button>
                </td>
                <td className="py-1.5 pr-3">{sideText(t.side)}</td>
                <td className="py-1.5 pr-3">
                  {decimal(t.entry_price, digits)}{' '}
                  <span className="text-muted-foreground">
                    {t.entry_at.slice(5, 16).replace('T', ' ')}
                  </span>
                </td>
                <td className="py-1.5 pr-3">
                  {done
                    ? t.exits
                        .map((x) => `${decimal(x.price, digits)} (${REASONS[x.reason]})`)
                        .join(' · ')
                    : 'abierta'}
                </td>
                <td
                  className="py-1.5 pr-3"
                  title={`spread + slippage ${decimal(t.costs.spread_slippage, 2)} · comisión ${decimal(t.costs.commission, 2)} · financiación ${decimal(t.costs.funding, 2)}`}
                >
                  {done ? decimal(t.costs.total, 2) : '—'}
                </td>
                <td className={cn('py-1.5 pr-3 font-semibold', done && signed(t.net_pnl_account))}>
                  {done ? decimal(t.net_pnl_account, 2) : '—'}
                </td>
                <td className="py-1.5 pr-3">
                  {done && t.r_multiple ? decimal(t.r_multiple, 2) : '—'}
                </td>
              </tr>
            )
          })}
          {pending.length > 0 && (
            <tr>
              <td colSpan={7} className="py-1.5 text-muted-foreground">
                Señal en esta vela: la entrada es en la apertura de la siguiente.
              </td>
            </tr>
          )}
        </tbody>
      </table>
    </div>
  )
}
