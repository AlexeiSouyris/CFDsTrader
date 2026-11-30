/**
 * Lección 5.2 (#925): replay de las barridas (sweeps) y las rupturas de estructura (BOS y CHoCH).
 * Se avanza vela por vela sobre las velas cerradas de 15 m de IG y cada evento aparece recién en
 * la vela que lo confirma: el sweep al cierre de su vela, el BOS o el CHoCH al cierre de la vela
 * que rompe. Los eventos los detecta el motor (`liquidity_view.v1` → `analysis.layers`, de
 * `cfds_backtest::chart_layers`, las mismas capas del gráfico, #921); la UI solo esconde lo que
 * todavía no pasó en el replay y dibuja.
 */
import { useId, useState } from 'react'

import type { ChartLayers } from '@/lib/analysis-contracts'
import { decimal } from '@/lib/format'
import {
  fetchLiquidityView,
  instrumentLabel,
  useInstrumentNames,
  useInstruments,
} from '@/lib/liquidity-api'
import type { LiquidityViewData } from '@/lib/liquidity-contracts'
import { cn } from '@/lib/utils'

import { EngineStatus, Footnote, field, label } from './parts'
import { useEngine } from './use-engine'

const W = 480
const H = 220
const PAD = { left: 4, right: 4, top: 8, bottom: 8 }
/** Velas que entran en el replay (las últimas de la vista) y con cuántas arranca. */
const WINDOW = 160
const START = 40

const btn =
  'min-h-9 rounded-sm border border-border px-3 text-[12.5px] font-semibold transition-colors hover:bg-surface disabled:opacity-50'

type Bar = { start: string; open: string; high: string; low: string; close: string }
type Event =
  | { kind: 'sweep'; index: number; side: 'long' | 'short'; level: string }
  | {
      kind: 'bos' | 'choch'
      index: number
      side: 'long' | 'short'
      level: string
      pivot_index: number
    }

/** Los eventos del motor, en orden de confirmación. */
function eventsOf(l: ChartLayers): Event[] {
  const out: Event[] = [
    ...l.sweeps.map((s) => ({ kind: 'sweep' as const, ...s })),
    ...l.structure.map((s) => ({ ...s })),
  ]
  return out.sort((a, b) => a.index - b.index)
}

const NAME: Record<Event['kind'], string> = { sweep: 'Sweep', bos: 'BOS', choch: 'CHoCH' }
const SIDE: Record<'long' | 'short', string> = { long: 'alcista', short: 'bajista' }

export function SweepReplay() {
  const id = useId()
  const catalog = useInstruments()
  const names = useInstrumentNames()
  const ids =
    catalog.status === 'ok' && Array.isArray(catalog.data?.instruments)
      ? catalog.data.instruments.map((i) => i.id)
      : []
  const [picked, setPicked] = useState<string | null>(null)
  const instrument =
    picked ?? (catalog.status === 'ok' ? catalog.data.default_instrument : null) ?? ids[0] ?? ''
  const state = useEngine(instrument, (signal) => fetchLiquidityView(instrument, '15m', signal), 0)
  return (
    <div className="grid gap-3" data-widget="sweep-replay">
      <label className={cn(label, 'w-56')} htmlFor={`${id}-instrument`}>
        Instrumento
        <select
          id={`${id}-instrument`}
          className={field}
          value={instrument}
          onChange={(e) => setPicked(e.target.value)}
        >
          {ids.map((i) => (
            <option key={i} value={i}>
              {instrumentLabel(names, i)}
            </option>
          ))}
        </select>
      </label>
      {state.status === 'ok' ? (
        <Replay key={`${instrument}|${state.data.as_of}`} v={state.data} />
      ) : (
        <EngineStatus
          state={state}
          idle={
            catalog.status === 'error'
              ? 'Sin el catálogo del motor no hay instrumentos para elegir.'
              : 'Pidiendo los instrumentos al motor…'
          }
        />
      )}
      <Footnote>
        Velas cerradas de 15 m de IG. Sweep: la vela barre un alto o un bajo de 1 h y cierra del
        otro lado. BOS: rompe al cierre el último pivote de 15 m a favor de la estructura; CHoCH: en
        contra. Un evento no aparece antes del cierre de la vela que lo confirma. No son señales.
      </Footnote>
    </div>
  )
}

function Replay({ v }: { v: LiquidityViewData }) {
  const layers = v.analysis?.layers
  const all = v.candles as Bar[]
  const offset = Math.max(0, all.length - WINDOW)
  const bars = all.slice(offset)
  const n = bars.length
  const [cursor, setCursor] = useState(Math.min(START, n))
  if (!layers || n === 0)
    return (
      <p role="status" className="text-[12.5px] text-muted-foreground">
        {n === 0
          ? `El motor no tiene velas de 15 m de ${v.instrument_id} guardadas.`
          : 'El motor no mandó las capas de sweep y estructura en esta vista.'}
      </p>
    )
  // índices de la ventana: un evento se ve si su vela ya cerró en el replay
  const events = eventsOf(layers)
    .map((e) => ({ ...e, at: e.index - offset }))
    .filter((e) => e.at >= 0 && e.at < cursor)
  const shown = bars.slice(0, cursor)
  const latest = events[events.length - 1]
  return (
    <div className="grid gap-2.5">
      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          className={btn}
          disabled={cursor >= n}
          onClick={() => setCursor(cursor + 1)}
        >
          Vela siguiente
        </button>
        <button
          type="button"
          className={btn}
          disabled={cursor >= n}
          onClick={() => setCursor(Math.min(n, cursor + 10))}
        >
          +10 velas
        </button>
        <button
          type="button"
          className={btn}
          disabled={cursor <= START}
          onClick={() => setCursor(Math.min(START, n))}
        >
          Empezar de nuevo
        </button>
      </div>
      <Chart bars={shown} total={n} events={events} />
      <p aria-live="polite" className="text-[12.5px] tabular-nums">
        {`Vela ${cursor} de ${n} (cierre ${shown[shown.length - 1]?.start.slice(0, 16).replace('T', ' ')} + 15 min, UTC). `}
        {latest
          ? `Último evento confirmado: ${NAME[latest.kind]} ${SIDE[latest.side]} en la vela ${latest.at + 1}.`
          : 'Todavía no hay eventos confirmados en el replay.'}
      </p>
      {events.length > 0 && (
        <ul className="grid max-h-40 gap-0.5 overflow-auto text-[12px]">
          {[...events].reverse().map((e) => (
            <li key={`${e.kind}-${e.index}-${e.side}`} className="tabular-nums">
              <span className={e.side === 'long' ? 'text-up' : 'text-down'}>
                {NAME[e.kind]} {SIDE[e.side]}
              </span>{' '}
              · vela {e.at + 1} · nivel {decimal(e.level)}
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}

function Chart({
  bars,
  total,
  events,
}: {
  bars: Bar[]
  total: number
  events: (Event & { at: number })[]
}) {
  if (bars.length === 0) return null
  // de texto a número solo para ubicar en pantalla
  const hi = Math.max(...bars.map((b) => Number(b.high)))
  const lo = Math.min(...bars.map((b) => Number(b.low)))
  const slot = (W - PAD.left - PAD.right) / total
  const x = (i: number) => PAD.left + slot * (i + 0.5)
  const y = (p: number) => PAD.top + ((hi - p) / (hi - lo || 1)) * (H - PAD.top - PAD.bottom)
  return (
    <svg
      viewBox={`0 0 ${W} ${H}`}
      className="w-full max-w-[640px]"
      role="img"
      aria-label={`Replay de ${bars.length} velas con ${events.length} eventos confirmados`}
    >
      {bars.map((b, i) => {
        const up = Number(b.close) >= Number(b.open)
        const top = y(Math.max(Number(b.open), Number(b.close)))
        const bottom = y(Math.min(Number(b.open), Number(b.close)))
        return (
          <g key={b.start} className={up ? 'text-up' : 'text-down'}>
            <line
              x1={x(i)}
              x2={x(i)}
              y1={y(Number(b.high))}
              y2={y(Number(b.low))}
              stroke="currentColor"
              strokeWidth={0.7}
            />
            <rect
              x={x(i) - slot * 0.35}
              y={top}
              width={slot * 0.7}
              height={Math.max(0.7, bottom - top)}
              fill="currentColor"
            />
          </g>
        )
      })}
      {events.map((e) => {
        const ly = y(Number(e.level))
        const tone = e.side === 'long' ? 'text-up' : 'text-down'
        if (e.kind === 'sweep')
          return (
            <g key={`s-${e.index}-${e.side}`} className={tone} data-event="sweep">
              <line
                x1={x(e.at) - slot * 3}
                x2={x(e.at) + slot}
                y1={ly}
                y2={ly}
                stroke="currentColor"
                strokeDasharray="2 2"
                strokeWidth={0.8}
              />
              <text
                x={x(e.at)}
                y={ly + (e.side === 'long' ? 11 : -4)}
                fontSize={8}
                fill="currentColor"
                textAnchor="middle"
              >
                S
              </text>
            </g>
          )
        return (
          <g key={`b-${e.index}-${e.kind}`} className={tone} data-event={e.kind}>
            <line
              x1={x(Math.max(0, e.pivot_index - (e.index - e.at)))}
              x2={x(e.at)}
              y1={ly}
              y2={ly}
              stroke="currentColor"
              strokeWidth={0.9}
            />
            <text x={x(e.at) + 2} y={ly - 3} fontSize={8} fill="currentColor">
              {NAME[e.kind]}
            </text>
          </g>
        )
      })}
    </svg>
  )
}
