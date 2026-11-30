/**
 * Lección 6.1 (#925): el ATR con un deslizador de período. Cada cambio lo recalcula el motor
 * (`academy_tool_atr.v1`: `wilder_atr` sobre las últimas velas cerradas de 15 m de IG); la UI solo
 * dibuja las velas y la línea que llegan. Escalar a píxeles es dibujo, no un cálculo de trading.
 */
import { useId, useState } from 'react'

import { fetchAtr, type AtrSeries } from '@/lib/academy-tools'
import { decimal, priceDigits } from '@/lib/format'
import { instrumentLabel, useInstrumentNames, useInstruments } from '@/lib/liquidity-api'
import { cn } from '@/lib/utils'

import { EngineStatus, Footnote, field, label } from './parts'
import { useEngine } from './use-engine'

const W = 480
const PRICE_H = 150
const ATR_H = 70
const GAP = 10
const PAD = { left: 4, right: 4, top: 6 }
/** Período del ATR de la lección y los límites que acepta el motor. */
const DEFAULT_PERIOD = 14
const MIN_PERIOD = 2
const MAX_PERIOD = 100

export function AtrPeriod() {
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
  const [period, setPeriod] = useState(DEFAULT_PERIOD)
  const state = useEngine(instrument ? `${instrument}|${period}` : '', (signal) =>
    fetchAtr(instrument, period, signal),
  )
  return (
    <div className="grid gap-3" data-widget="atr-period">
      <div className="flex flex-wrap items-end gap-3">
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
        <label className={cn(label, 'min-w-56 flex-1')} htmlFor={`${id}-period`}>
          Período del ATR: <span className="font-mono text-foreground">{period}</span>
          <input
            id={`${id}-period`}
            type="range"
            min={MIN_PERIOD}
            max={MAX_PERIOD}
            value={period}
            onChange={(e) => setPeriod(Number(e.target.value))}
            className="mt-2 block w-full accent-[var(--chart-accent)]"
          />
        </label>
      </div>
      {state.status === 'ok' ? (
        <Chart s={state.data} />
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
        Velas cerradas de 15 minutos de IG. Un período corto sigue cada vela y salta con una sola
        vela grande; uno largo cambia despacio. El motor lo calcula con más velas de las que se ven,
        así el calentamiento no aparece.
      </Footnote>
    </div>
  )
}

function Chart({ s }: { s: AtrSeries }) {
  const n = s.candles.length
  if (n === 0)
    return (
      <p role="status" className="text-[12.5px] text-muted-foreground">
        El motor no tiene velas cerradas de 15 m guardadas de {s.instrument_id} en los últimos días.
      </p>
    )
  const digits = Math.max(2, priceDigits(s.candles.map((c) => c.close)))
  // de texto a número solo para ubicar en pantalla
  const hi = Math.max(...s.candles.map((c) => Number(c.high)))
  const lo = Math.min(...s.candles.map((c) => Number(c.low)))
  const atrs = s.atr.map((a) => (a === null ? null : Number(a)))
  const amax = Math.max(0, ...atrs.map((a) => a ?? 0)) || 1
  const slot = (W - PAD.left - PAD.right) / n
  const x = (i: number) => PAD.left + slot * (i + 0.5)
  const py = (p: number) => PAD.top + ((hi - p) / (hi - lo || 1)) * (PRICE_H - PAD.top)
  const atrTop = PRICE_H + GAP
  const ay = (a: number) => atrTop + ATR_H - (a / amax) * (ATR_H - 4)
  const path = atrs
    .map((a, i) => (a === null ? null : `${x(i).toFixed(1)},${ay(a).toFixed(1)}`))
    .filter(Boolean)
    .join(' ')
  const last = s.atr[n - 1]
  return (
    <figure className="grid gap-1">
      <svg
        viewBox={`0 0 ${W} ${PRICE_H + GAP + ATR_H}`}
        className="w-full max-w-[640px]"
        role="img"
        aria-label={`Últimas ${n} velas de 15 m de ${s.instrument_id} y su ATR(${s.period})`}
      >
        {s.candles.map((c, i) => {
          const up = Number(c.close) >= Number(c.open)
          const top = py(Math.max(Number(c.open), Number(c.close)))
          const bottom = py(Math.min(Number(c.open), Number(c.close)))
          return (
            <g key={c.start} className={up ? 'text-up' : 'text-down'}>
              <line
                x1={x(i)}
                x2={x(i)}
                y1={py(Number(c.high))}
                y2={py(Number(c.low))}
                stroke="currentColor"
                strokeWidth={0.8}
              />
              <rect
                x={x(i) - slot * 0.35}
                y={top}
                width={slot * 0.7}
                height={Math.max(0.8, bottom - top)}
                fill="currentColor"
              />
            </g>
          )
        })}
        <line
          x1={0}
          x2={W}
          y1={atrTop}
          y2={atrTop}
          className="text-border"
          stroke="currentColor"
          strokeWidth={0.6}
        />
        <polyline
          points={path}
          fill="none"
          stroke="var(--chart-accent)"
          strokeWidth={1.4}
          data-atr-line
        />
      </svg>
      <figcaption aria-live="polite" className="text-[12.5px] tabular-nums">
        ATR({s.period}) de la última vela cerrada:{' '}
        <strong className="font-mono">{last === null ? '—' : decimal(last, digits)}</strong> puntos
        {last === null && ' (faltan velas para calcularlo)'}
      </figcaption>
    </figure>
  )
}
