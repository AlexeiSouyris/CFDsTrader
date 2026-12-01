/**
 * Correlación móvil (#1039): mapa de calor de la correlación de los cambios diarios entre cada par
 * de series, en la ventana elegida, con los quiebres de régimen que marca el motor. Todo lo
 * calcula el motor (`gateway_correlation.v1`); acá solo se ubica en una tabla. Descriptivo, no es
 * una señal.
 */
import { useState } from 'react'

import { ScrollRegion } from '@/components/ui/scroll-region'
import { Segmented } from '@/components/ui/segmented'
import { Note } from '@/components/ui/seasonality-panel'
import type { GatewayCorrelation } from '@/lib/analytics-contracts'
import { useCorrelation } from '@/lib/analytics-api'
import { dateUtc, signed } from '@/lib/format'

const day = (d: string) => dateUtc(`${d}T00:00:00Z`)

/** Color de una celda: verde positiva, roja negativa; la intensidad solo es presentación. */
function cellStyle(t: string | null) {
  if (t === null) return undefined
  const v = Number(t)
  const a = Math.round((Math.abs(v) * 0.6 + 0.05) * 100)
  return {
    backgroundColor: `color-mix(in srgb, ${v >= 0 ? 'var(--chart-up)' : 'var(--chart-down)'} ${a}%, transparent)`,
  }
}

function Matrix({ d, w }: { d: GatewayCorrelation; w: number }) {
  const value = (a: string, b: string) => {
    const p = d.pairs.find((x) => (x.a === a && x.b === b) || (x.a === b && x.b === a))
    return p ? { v: p.values[w] ?? null, brk: p.in_break } : { v: null, brk: false }
  }
  return (
    <ScrollRegion label="Correlación por par">
      <table className="w-full min-w-[36rem] text-center text-[11.5px] tabular-nums">
        <thead>
          <tr className="text-[11px] text-muted-foreground">
            <th scope="col" className="py-1 text-left font-semibold">
              Serie
            </th>
            {d.series.map((s) => (
              <th key={s.id} scope="col" className="px-1 py-1 font-semibold">
                {s.id}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {d.series.map((row) => (
            <tr key={row.id}>
              <th scope="row" className="py-0.5 pr-2 text-left font-semibold">
                {row.id}
                {row.last_date === null && (
                  <span className="ml-1 font-normal text-muted-foreground">(sin datos)</span>
                )}
              </th>
              {d.series.map((col) => {
                if (col.id === row.id)
                  return (
                    <td key={col.id} className="py-0.5 text-muted-foreground">
                      —
                    </td>
                  )
                const { v, brk } = value(row.id, col.id)
                return (
                  <td
                    key={col.id}
                    className="px-0.5 py-0.5"
                    style={cellStyle(v)}
                    data-break={brk || undefined}
                  >
                    {v === null ? '·' : signed(v, 2)}
                    {brk && <span aria-label="quiebre de régimen"> ◆</span>}
                  </td>
                )
              })}
            </tr>
          ))}
        </tbody>
      </table>
    </ScrollRegion>
  )
}

export function CorrelationPanel() {
  const r = useCorrelation()
  const [w, setW] = useState(0)
  if (r.status !== 'ok')
    return (
      <Note>
        {r.status === 'loading'
          ? 'Pidiendo la correlación al gateway…'
          : 'Sin conexión con el gateway: no hay correlación para mostrar.'}
      </Note>
    )
  const d = r.data
  const id = (x: string) => d.series.find((s) => s.id === x)?.label ?? x
  const breaks = d.pairs.filter((p) => p.breaks.length > 0 || p.in_break)
  const win = d.windows[w] ?? d.windows[0]
  return (
    <section
      aria-labelledby="correlation-title"
      className="grid grid-cols-[minmax(0,1fr)] gap-3"
      data-correlation
    >
      <header className="grid gap-1">
        <h2 id="correlation-title" className="text-[14px] font-bold">
          Correlación móvil
        </h2>
        <p className="text-[11.5px] font-semibold tracking-[0.04em] text-muted-foreground uppercase">
          {d.label}
        </p>
      </header>
      <Segmented
        label="Ventana"
        options={d.windows.map(String)}
        value={String(win)}
        onChange={(o) => setW(d.windows.indexOf(Number(o)))}
        format={(o) => `${o} días`}
      />
      <Matrix d={d} w={w} />
      <div className="grid gap-1 text-[12px]" data-breaks>
        <h3 className="text-[12.5px] font-bold">Quiebres de régimen</h3>
        {breaks.length === 0 ? (
          <p className="text-muted-foreground">
            Ninguno en los últimos {d.break_lookback} días comunes.
          </p>
        ) : (
          <ul className="grid gap-0.5">
            {breaks.map((p) => (
              <li key={`${p.a}-${p.b}`}>
                <span className="font-semibold">
                  {id(p.a)} · {id(p.b)}
                </span>
                {p.in_break && <span> — sigue en quiebre</span>}
                {p.breaks.length > 0 && (
                  <span className="text-muted-foreground">
                    {' '}
                    (empezó: {p.breaks.map(day).join(', ')})
                  </span>
                )}
              </li>
            ))}
          </ul>
        )}
      </div>
      <p className="text-[11.5px] text-muted-foreground">
        Pearson de los cambios diarios (retorno; diferencia para el bono) en los últimos {win} días
        con dato en las dos series, solo con barras cerradas o publicadas. ◆ quiebre: la ventana de{' '}
        {d.windows[0]} días se aleja {d.break_threshold.replace('.', ',')} o más de la de{' '}
        {d.windows.at(-1)}. Correlación no es causa y cambia con el tiempo.
      </p>
    </section>
  )
}
