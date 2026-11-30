/**
 * Lección 5.4 (#925): la diferencia real − placebo de H5.1 mes por mes, con su promedio, una banda
 * de ± 2 errores estándar y el promedio de cada año (`academy_tool_fvg_placebo.v1`: la serie que
 * exportó la corrida del programa 5; promedio, banda y años los arma el motor). La UI dibuja.
 */
import { useState } from 'react'

import { Segmented } from '@/components/ui/segmented'
import { fetchFvgPlacebo, type FvgSeries } from '@/lib/academy-tools'
import { decimal, signed } from '@/lib/format'
import { cn } from '@/lib/utils'

import { EngineStatus, Footnote } from './parts'
import { useEngine } from './use-engine'

const W = 480
const H = 180
const PAD = { left: 4, right: 4, top: 8, bottom: 8 }

export function FvgPlacebo() {
  const state = useEngine('fvg', (signal) => fetchFvgPlacebo(signal), 0)
  const [tf, setTf] = useState<string | null>(null)
  if (state.status !== 'ok') return <EngineStatus state={state} idle="" />
  const r = state.data
  const s = r.series.find((x) => x.timeframe === tf) ?? r.series[0]
  if (!s) return null
  return (
    <div className="grid gap-3" data-widget="fvg-placebo">
      <Segmented
        label="Timeframe"
        options={r.series.map((x) => x.timeframe)}
        value={s.timeframe}
        format={(t) => {
          const x = r.series.find((y) => y.timeframe === t)
          return `${t}${x?.votes ? ' (vota)' : ' (descriptivo)'}`
        }}
        onChange={setTf}
      />
      <Chart s={s} />
      <p aria-live="polite" className="text-[12.5px] tabular-nums">
        Promedio <strong className="font-mono">{signed(s.mean, 4)} ATR</strong> por mes en{' '}
        {s.months.length} meses; banda {signed(s.band_low, 4)} a {signed(s.band_high, 4)}. Por
        debajo de cero: el FVG reacciona un poco <strong>menos</strong> que un precio cualquiera.
      </p>
      <ul
        className="flex flex-wrap gap-1.5 text-[11.5px] tabular-nums"
        aria-label="Promedio por año"
      >
        {s.years.map((y) => (
          <li
            key={y.year}
            className={cn(
              'rounded-sm border border-border px-1.5 py-0.5',
              y.mean.startsWith('-') ? 'text-down' : 'text-up',
            )}
          >
            {y.year}: {signed(y.mean, 3)}
          </li>
        ))}
      </ul>
      <Footnote>
        {r.result_ids.join(' y ')}: serie que exportó la corrida (
        <code className="font-mono">{r.source}</code>). Cada barra es un mes: la reacción media de
        los toques reales menos la de sus placebos, en ATR. La banda es ± 2 errores estándar
        simples, para mirar; la prueba que vota (con Newey-West) está en el informe del programa 5.
      </Footnote>
    </div>
  )
}

function Chart({ s }: { s: FvgSeries }) {
  const n = s.months.length
  if (n === 0) return null
  // de texto a número solo para ubicar en pantalla
  const ds = s.months.map((m) => Number(m.d))
  const hi = Math.max(0, Number(s.band_high), ...ds)
  const lo = Math.min(0, Number(s.band_low), ...ds)
  const slot = (W - PAD.left - PAD.right) / n
  const x = (i: number) => PAD.left + slot * i
  const y = (v: number) => PAD.top + ((hi - v) / (hi - lo || 1)) * (H - PAD.top - PAD.bottom)
  const zero = y(0)
  return (
    <svg
      viewBox={`0 0 ${W} ${H}`}
      className="w-full max-w-[640px]"
      role="img"
      aria-label={`Real menos placebo por mes, ${s.timeframe}: ${n} meses, promedio ${decimal(s.mean, 4)} ATR`}
    >
      <rect
        x={0}
        width={W}
        y={y(Number(s.band_high))}
        height={Math.max(0.5, y(Number(s.band_low)) - y(Number(s.band_high)))}
        fill="var(--info)"
        opacity={0.15}
        data-band
      />
      {ds.map((d, i) => (
        <rect
          key={s.months[i]!.month}
          x={x(i) + slot * 0.1}
          width={slot * 0.8}
          y={d >= 0 ? y(d) : zero}
          height={Math.max(0.5, Math.abs(y(d) - zero))}
          className={d >= 0 ? 'text-up' : 'text-down'}
          fill="currentColor"
          opacity={0.75}
        />
      ))}
      <line
        x1={0}
        x2={W}
        y1={zero}
        y2={zero}
        className="text-border"
        stroke="currentColor"
        strokeWidth={0.6}
      />
      <line
        x1={0}
        x2={W}
        y1={y(Number(s.mean))}
        y2={y(Number(s.mean))}
        stroke="var(--chart-accent)"
        strokeWidth={1.2}
        data-mean
      />
    </svg>
  )
}
