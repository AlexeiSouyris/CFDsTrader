/**
 * Lección 11.5 (#967): un día real de los futuros, vela por vela, con los niveles de sesión
 * apareciendo recién cuando cierra su ventana (ORB, initial balance, overnight, día anterior y área
 * de valor del día anterior). El motor sortea el día (solo del período de investigación) y calcula
 * todo (`academy_session_flow.v1`); la UI esconde las velas que todavía no cerraron en el replay y
 * dibuja. `SessionChart` también lo usa el ejercicio de la lección 11.7.
 */
import { RefreshCw } from 'lucide-react'
import { useState } from 'react'

import { Segmented } from '@/components/ui/segmented'
import { decimal } from '@/lib/format'
import {
  LEVEL_NAME,
  levelsAt,
  type LevelKind,
  type SessionFlowDay,
  type SessionLevel,
} from '@/lib/widget-session-flow-api'

import { EngineStatus, Footnote } from './parts'
import { btn, openIndex, useSessionDay } from './session-day'

export function SessionLevelsReplay() {
  const { state, pick, redraw } = useSessionDay()
  return (
    <div className="grid gap-3" data-widget="session-levels">
      {state.status === 'ok' ? (
        <Replay key={`${state.data.instrument_id}|${state.data.seed}`} d={state.data} pick={pick}>
          <button type="button" className={btn} onClick={redraw}>
            <RefreshCw aria-hidden="true" className="size-3.5" />
            Otro día
          </button>
        </Replay>
      ) : (
        <EngineStatus state={state} idle="Pidiendo un día al motor…" />
      )}
      <Footnote>
        Velas cerradas de 15 m de los futuros (no del CFD), de un día del período de investigación.
        Horas en UTC; la sesión es la de Nueva York (09:30–16:00 hora local). Un nivel aparece
        recién cuando cerró la última vela de su ventana. Son niveles, no señales.
      </Footnote>
    </div>
  )
}

function Replay({
  d,
  pick,
  children,
}: {
  d: SessionFlowDay
  pick: (id: string) => void
  children: React.ReactNode
}) {
  const start = openIndex(d)
  const n = d.candles.length
  const [cursor, setCursor] = useState(start)
  const shown = levelsAt(d, cursor)
  const bar = d.candles[cursor]
  return (
    <div className="grid gap-2.5">
      <div className="flex flex-wrap items-end gap-2">
        <Segmented
          label="Instrumento"
          options={d.instruments}
          value={d.instrument_id}
          onChange={pick}
        />
        <button
          type="button"
          className={btn}
          disabled={cursor >= n - 1}
          onClick={() => setCursor(cursor + 1)}
        >
          Vela siguiente
        </button>
        <button
          type="button"
          className={btn}
          disabled={cursor >= n - 1}
          onClick={() => setCursor(Math.min(n - 1, cursor + 4))}
        >
          +1 hora
        </button>
        <button
          type="button"
          className={btn}
          disabled={cursor <= start}
          onClick={() => setCursor(start)}
        >
          Volver a la apertura
        </button>
        {children}
      </div>
      <SessionChart d={d} cursor={cursor} levels={shown} />
      <p aria-live="polite" className="text-[12.5px] tabular-nums">
        {`Sesión del ${d.day} (anterior: ${d.prior_day ?? '—'}). Cerró la vela de ${bar?.start.slice(11, 16) ?? ''} UTC. `}
        {`${shown.length} niveles existen a esta hora.`}
      </p>
      <LevelList levels={shown} />
    </div>
  )
}

export function LevelList({ levels }: { levels: SessionLevel[] }) {
  if (levels.length === 0)
    return <p className="text-[12px] text-muted-foreground">Todavía no existe ningún nivel.</p>
  return (
    <ul className="grid gap-0.5 text-[12px] sm:grid-cols-2" data-testid="session-levels">
      {levels.map((l) => (
        <li key={l.kind} className="tabular-nums" data-level={l.kind}>
          <span className={TONE[l.kind]}>{LEVEL_NAME[l.kind]}</span> · {decimal(l.price)} · desde{' '}
          {l.exists_from.slice(11, 16)} UTC
        </li>
      ))}
    </ul>
  )
}

const TONE: Record<LevelKind, string> = {
  or_high: 'text-primary',
  or_low: 'text-primary',
  ib_high: 'text-up',
  ib_low: 'text-up',
  on_high: 'text-muted-foreground',
  on_low: 'text-muted-foreground',
  pd_high: 'text-down',
  pd_low: 'text-down',
  pd_vah: 'text-foreground',
  pd_poc: 'text-foreground',
  pd_val: 'text-foreground',
}

const W = 520
const H = 240
const PAD = { left: 4, right: 70, top: 8, bottom: 8 }

/**
 * Las velas hasta `cursor` y los niveles que se le pasan. Solo dibuja: lleva los precios del
 * motor a la pantalla. `marks` (opcional) rodea velas por índice.
 */
export function SessionChart({
  d,
  cursor,
  levels,
  marks = [],
}: {
  d: SessionFlowDay
  cursor: number
  levels: SessionLevel[]
  marks?: { index: number; tone: string }[]
}) {
  const bars = d.candles.slice(0, cursor + 1)
  if (bars.length === 0) return null
  // de texto a número solo para ubicar en pantalla
  const prices = [
    ...bars.flatMap((b) => [Number(b.high), Number(b.low)]),
    ...levels.map((l) => Number(l.price)),
  ]
  const hi = Math.max(...prices)
  const lo = Math.min(...prices)
  const slot = (W - PAD.left - PAD.right) / d.candles.length
  const x = (i: number) => PAD.left + slot * (i + 0.5)
  const y = (p: number) => PAD.top + ((hi - p) / (hi - lo || 1)) * (H - PAD.top - PAD.bottom)
  const open = openIndex(d)
  const time = (t: string) => d.candles.findIndex((c) => c.start >= t)
  return (
    <svg
      viewBox={`0 0 ${W} ${H}`}
      className="w-full max-w-[720px]"
      role="img"
      aria-label={`${bars.length} velas y ${levels.length} niveles de sesión`}
    >
      <line
        x1={x(open) - slot / 2}
        x2={x(open) - slot / 2}
        y1={PAD.top}
        y2={H - PAD.bottom}
        stroke="currentColor"
        strokeDasharray="1 3"
        className="text-muted-foreground"
      />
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
              strokeWidth={0.6}
            />
            <rect
              x={x(i) - slot * 0.35}
              y={top}
              width={slot * 0.7}
              height={Math.max(0.6, bottom - top)}
              fill="currentColor"
            />
          </g>
        )
      })}
      {levels.map((l) => {
        const from = Math.max(0, time(l.window_start))
        const ly = y(Number(l.price))
        return (
          <g key={l.kind} className={TONE[l.kind]} data-chart-level={l.kind}>
            <line
              x1={x(from) - slot / 2}
              x2={W - PAD.right}
              y1={ly}
              y2={ly}
              stroke="currentColor"
              strokeWidth={0.8}
              strokeDasharray={l.kind.startsWith('pd_v') || l.kind === 'pd_poc' ? '3 2' : undefined}
            />
            <text x={W - PAD.right + 2} y={ly + 3} fontSize={7.5} fill="currentColor">
              {LEVEL_NAME[l.kind]}
            </text>
          </g>
        )
      })}
      {marks.map((m) => (
        <circle
          key={`m-${m.index}`}
          cx={x(m.index)}
          cy={y(Number(d.candles[m.index]?.low ?? 0)) + 6}
          r={3}
          className={m.tone}
          fill="currentColor"
        />
      ))}
    </svg>
  )
}
