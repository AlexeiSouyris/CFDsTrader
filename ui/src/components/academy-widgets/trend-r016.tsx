/**
 * Lección 10.5 (#925): la prueba R016 mes a mes. Tendencia de 12 meses (antes y después del
 * estrés de costos) contra comprar y mantener, en la cartera o en cada índice
 * (`academy_tool_trend.v1`: los retornos guardados de la ronda 2; la cartera y los acumulados los
 * arma el motor). La UI solo dibuja: pasar a píxeles no es un cálculo de trading.
 */
import { useState } from 'react'

import { Segmented } from '@/components/ui/segmented'
import { fetchTrendR016, type TrendSeries } from '@/lib/academy-tools'
import { signedPercent } from '@/lib/format'
import { instrumentName, useInstrumentNames } from '@/lib/liquidity-api'

import { EngineStatus, Footnote } from './parts'
import { useEngine } from './use-engine'

const W = 480
const CUM_H = 150
const BAR_H = 60
const GAP = 12
const PAD = { left: 4, right: 4, top: 6 }

const LINES = [
  ['hold_cum', 'Comprar y mantener', 'var(--muted-foreground)'],
  ['trend_cum', 'Tendencia 12 meses', 'var(--chart-accent)'],
  ['trend_stressed_cum', 'Tendencia, costos × 1,5', 'var(--info)'],
] as const

export function TrendR016() {
  const state = useEngine('r016', (signal) => fetchTrendR016(signal), 0)
  const names = useInstrumentNames()
  const [id, setId] = useState('cartera')
  if (state.status !== 'ok') return <EngineStatus state={state} idle="" />
  const r = state.data
  const s = r.series.find((x) => x.id === id) ?? r.series[0]
  if (!s) return null
  const label = (x: string) => (x === 'cartera' ? 'Cartera' : instrumentName(names, x))
  return (
    <div className="grid gap-3" data-widget="trend-r016">
      <div className="overflow-x-auto">
        <Segmented
          label="Serie"
          options={r.series.map((x) => x.id)}
          value={s.id}
          format={label}
          onChange={setId}
        />
      </div>
      <Chart s={s} />
      <dl className="grid grid-cols-1 gap-x-4 gap-y-1.5 text-[12.5px] sm:grid-cols-3">
        <Mean k="Tendencia, por mes" v={s.trend_mean} />
        <Mean k="Con costos × 1,5" v={s.trend_stressed_mean} />
        <Mean k="Comprar y mantener" v={s.hold_mean} />
      </dl>
      <Footnote>
        {r.result_id}, en {r.currency}: retornos guardados por la corrida (
        <code className="font-mono">{r.source}</code>), con los costos del CFD. Arriba, el
        crecimiento acumulado; abajo, la tendencia mes a mes. La cartera es el promedio de los
        índices. Resultados pasados de una prueba: no anticipan nada.
      </Footnote>
    </div>
  )
}

function Mean({ k, v }: { k: string; v: string }) {
  return (
    <div className="min-w-0">
      <dt className="text-[11px] text-muted-foreground">{k}</dt>
      <dd className="font-mono font-semibold tabular-nums">{signedPercent(v, 3)} %</dd>
    </div>
  )
}

function Chart({ s }: { s: TrendSeries }) {
  const m = s.months
  const n = m.length
  if (n === 0) return null
  // de texto a número solo para ubicar en pantalla
  const cums = LINES.flatMap(([k]) => m.map((x) => Number(x[k])))
  const hi = Math.max(0, ...cums)
  const lo = Math.min(0, ...cums)
  const slot = (W - PAD.left - PAD.right) / n
  const x = (i: number) => PAD.left + slot * (i + 0.5)
  const y = (v: number) => PAD.top + ((hi - v) / (hi - lo || 1)) * (CUM_H - PAD.top)
  const rets = m.map((v) => Number(v.trend))
  const rmax = Math.max(...rets.map(Math.abs)) || 1
  const mid = CUM_H + GAP + BAR_H / 2
  const first = m[0]!.month
  const last = m[n - 1]!.month
  return (
    <figure className="grid gap-1">
      <svg
        viewBox={`0 0 ${W} ${CUM_H + GAP + BAR_H}`}
        className="w-full max-w-[640px]"
        role="img"
        aria-label={`Crecimiento acumulado y retorno mensual de ${s.id}, de ${first} a ${last}`}
      >
        <line
          x1={0}
          x2={W}
          y1={y(0)}
          y2={y(0)}
          className="text-border"
          stroke="currentColor"
          strokeWidth={0.6}
        />
        {LINES.map(([k, , color]) => (
          <polyline
            key={k}
            data-line={k}
            points={m.map((v, i) => `${x(i).toFixed(1)},${y(Number(v[k])).toFixed(1)}`).join(' ')}
            fill="none"
            stroke={color}
            strokeWidth={1.4}
          />
        ))}
        {rets.map((v, i) => {
          const h = (Math.abs(v) / rmax) * (BAR_H / 2 - 2)
          return (
            <rect
              key={m[i]!.month}
              x={x(i) - slot * 0.4}
              y={v >= 0 ? mid - h : mid}
              width={slot * 0.8}
              height={Math.max(0.5, h)}
              className={v >= 0 ? 'text-up' : 'text-down'}
              fill="currentColor"
            />
          )
        })}
      </svg>
      <figcaption className="flex flex-wrap gap-x-4 gap-y-1 text-[11.5px] text-muted-foreground">
        {LINES.map(([k, name, color]) => (
          <span key={k} className="inline-flex items-center gap-1.5">
            <span aria-hidden="true" className="h-0.5 w-4" style={{ background: color }} />
            {name}: {signedPercent(m[n - 1]![k], 1)} %
          </span>
        ))}
        <span>
          {first} a {last}
        </span>
      </figcaption>
    </figure>
  )
}
