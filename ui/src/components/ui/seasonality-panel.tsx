/**
 * Estacionalidad (#1037): el año en curso de cada serie de la EIA contra la banda de los años
 * anteriores, y el mapa de retornos mensuales por instrumento. Todo lo calcula el motor
 * (`gateway_seasonality.v1`); acá solo se ubica en pantalla. Descriptivo, no es un pronóstico.
 */
import { useEffect, useState } from 'react'

import type { MonthlyInstrument, SeasonalSeries } from '@/lib/analytics-contracts'
import { useSeasonality } from '@/lib/analytics-api'
import { decimal, signed } from '@/lib/format'
import { ScrollRegion } from '@/components/ui/scroll-region'
import { LinkDot } from '@/components/ui/link-dot'
import { linkColorOf, linkedInstrument, onLinkInstrument, publishLink } from '@/lib/link-groups'

const MONTHS = ['Ene', 'Feb', 'Mar', 'Abr', 'May', 'Jun', 'Jul', 'Ago', 'Sep', 'Oct', 'Nov', 'Dic']

const UNIT: Record<SeasonalSeries['unit'], string> = {
  thousand_barrels: 'miles de barriles',
  thousand_barrels_per_day: 'miles de barriles por día',
  percent: '%',
  bcf: 'Bcf',
}

export function Note({ children }: { children: string }) {
  return (
    <p role="status" className="py-3 text-[12.5px] text-muted-foreground">
      {children}
    </p>
  )
}

/** Escala de dibujo (solo posición en pantalla, no es un cálculo de trading). */
const num = (t: string | null) => (t === null ? null : Number(t))

function BandChart({ s }: { s: SeasonalSeries }) {
  const W = 640
  const H = 200
  const pad = 6
  const all = s.weeks
    .flatMap((w) => [num(w.min), num(w.max), num(w.value)])
    .filter((v): v is number => v !== null)
  if (all.length === 0) return <Note>Sin valores para dibujar.</Note>
  const lo = Math.min(...all)
  const hi = Math.max(...all)
  const n = s.weeks.length
  const x = (i: number) => pad + (i * (W - 2 * pad)) / Math.max(n - 1, 1)
  const y = (v: number) => (hi === lo ? H / 2 : pad + ((hi - v) * (H - 2 * pad)) / (hi - lo))
  const line = (pick: (i: number) => number | null) =>
    s.weeks
      .map((_, i) => [i, pick(i)] as const)
      .filter((p): p is readonly [number, number] => p[1] !== null)
      .map(([i, v], k) => `${k === 0 ? 'M' : 'L'}${x(i).toFixed(1)},${y(v).toFixed(1)}`)
      .join(' ')
  const banded = s.weeks.map((w, i) => [i, num(w.min), num(w.max)] as const)
  const top = banded.filter((b) => b[2] !== null).map(([i, , v]) => `${x(i)},${y(v as number)}`)
  const bottom = banded
    .filter((b) => b[1] !== null)
    .reverse()
    .map(([i, v]) => `${x(i)},${y(v as number)}`)
  return (
    <svg
      viewBox={`0 0 ${W} ${H}`}
      role="img"
      aria-label={`${s.title}: ${s.year} contra la banda ${s.band_from}–${s.band_to}`}
      className="h-auto w-full"
      data-band-chart={s.series_id}
    >
      <polygon
        points={[...top, ...bottom].join(' ')}
        fill="var(--chart-accent)"
        fillOpacity={0.15}
      />
      <path
        d={line((i) => num(s.weeks[i].avg))}
        fill="none"
        stroke="var(--chart-pivot)"
        strokeDasharray="4 3"
        strokeWidth={1.5}
      />
      <path
        d={line((i) => num(s.weeks[i].value))}
        fill="none"
        stroke="var(--chart-signal)"
        strokeWidth={2}
      />
    </svg>
  )
}

function EiaBands({ series }: { series: SeasonalSeries[] }) {
  const withData = series.filter((s) => s.weeks.length > 0)
  const [id, setId] = useState(withData[0]?.series_id ?? '')
  const s = withData.find((x) => x.series_id === id) ?? withData[0]
  if (s === undefined) return <Note>El gateway todavía no tiene datos de la EIA guardados.</Note>
  const last = [...s.weeks].reverse().find((w) => w.value !== null)
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] gap-2" data-eia-band>
      <label className="flex flex-wrap items-center gap-2 text-[12px]">
        <span className="font-semibold">Serie</span>
        <select
          value={s.series_id}
          onChange={(e) => setId(e.target.value)}
          className="min-w-0 max-w-full rounded border border-border bg-surface px-2 py-1"
        >
          {withData.map((x) => (
            <option key={x.series_id} value={x.series_id}>
              {x.title}
            </option>
          ))}
        </select>
      </label>
      <BandChart s={s} />
      <p className="text-[11.5px] text-muted-foreground">
        <span style={{ color: 'var(--chart-signal)' }}>━</span> {s.year} ·{' '}
        <span style={{ color: 'var(--chart-pivot)' }}>┅</span> promedio {s.band_from}–{s.band_to} ·{' '}
        <span style={{ color: 'var(--chart-accent)' }}>█</span> mínimo a máximo de esos años, por
        semana ISO. Unidad: {UNIT[s.unit]}.
        {last && last.avg !== null && last.value !== null && (
          <>
            {' '}
            Semana {last.week}: {decimal(last.value)} (promedio {decimal(last.avg)}, banda{' '}
            {decimal(last.min ?? '0')} a {decimal(last.max ?? '0')}).
          </>
        )}
      </p>
    </div>
  )
}

/** Color de una celda: verde si subió, rojo si bajó; la intensidad solo es presentación. */
function cellStyle(t: string | null) {
  if (t === null) return undefined
  const v = Number(t)
  const a = Math.min(Math.abs(v) / 8, 1) * 0.55 + 0.08
  return {
    backgroundColor: `color-mix(in srgb, ${v >= 0 ? 'var(--chart-up)' : 'var(--chart-down)'} ${Math.round(a * 100)}%, transparent)`,
  }
}

/** El panel de los Estudios en los grupos de enlace (#1073). */
const LINK_PANEL = 'estudios'

function MonthlyHeatmap({ instruments }: { instruments: MonthlyInstrument[] }) {
  const has = (x: string) => instruments.some((i) => i.instrument_id === x)
  const [id, setId] = useState(() => {
    const color = linkColorOf(LINK_PANEL)
    const linked = color ? linkedInstrument(color)?.instrument : undefined
    return linked && has(linked) ? linked : (instruments[0]?.instrument_id ?? '')
  })
  // otro panel del mismo color cambió de instrumento: si el estudio lo tiene, lo sigue
  useEffect(
    () =>
      onLinkInstrument((d) => {
        if (d.source !== LINK_PANEL && linkColorOf(LINK_PANEL) === d.color && !d.feed)
          setId((prev) =>
            instruments.some((i) => i.instrument_id === d.instrument) ? d.instrument : prev,
          )
      }),
    [instruments],
  )
  const inst = instruments.find((i) => i.instrument_id === id) ?? instruments[0]
  if (inst === undefined || inst.rows.length === 0)
    return <Note>Sin meses terminados para mostrar.</Note>
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] gap-2" data-monthly-heatmap>
      <label className="flex flex-wrap items-center gap-2 text-[12px]">
        <LinkDot
          panel={LINK_PANEL}
          label="los Estudios"
          onJoin={(l) => !l.feed && has(l.instrument) && setId(l.instrument)}
        />
        <span className="font-semibold">Instrumento</span>
        <select
          value={inst.instrument_id}
          onChange={(e) => {
            setId(e.target.value)
            publishLink(LINK_PANEL, e.target.value)
          }}
          className="rounded border border-border bg-surface px-2 py-1"
        >
          {instruments.map((i) => (
            <option key={i.instrument_id} value={i.instrument_id}>
              {i.instrument_id}
            </option>
          ))}
        </select>
      </label>
      <ScrollRegion label="Retornos mensuales por año">
        <table className="w-full min-w-[40rem] text-center text-[11.5px] tabular-nums">
          <thead>
            <tr className="text-[11px] text-muted-foreground">
              <th scope="col" className="py-1 text-left font-semibold">
                Año
              </th>
              {MONTHS.map((m) => (
                <th key={m} scope="col" className="py-1 font-semibold">
                  {m}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {inst.rows.map((r) => (
              <tr key={r.year}>
                <th scope="row" className="py-0.5 pr-2 text-left font-semibold">
                  {r.year}
                </th>
                {r.months.map((m, i) => (
                  <td key={i} className="px-0.5 py-0.5" style={cellStyle(m)}>
                    {m === null ? '·' : signed(m, 1)}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
          <tfoot className="border-t border-border text-muted-foreground">
            <tr>
              <th scope="row" className="py-1 pr-2 text-left font-semibold">
                Promedio
              </th>
              {inst.stats.map((s) => (
                <td key={s.month} className="py-1" style={cellStyle(s.mean)}>
                  {s.mean === null ? '—' : signed(s.mean, 1)}
                </td>
              ))}
            </tr>
            <tr>
              <th scope="row" className="py-1 pr-2 text-left font-semibold">
                Subió
              </th>
              {inst.stats.map((s) => (
                <td key={s.month} className="py-1">
                  {s.n === 0 ? '—' : `${s.positive}/${s.n}`}
                </td>
              ))}
            </tr>
          </tfoot>
        </table>
      </ScrollRegion>
      <p className="text-[11.5px] text-muted-foreground">
        Retorno de cada mes terminado, en %: último cierre diario del mes contra el del mes
        anterior. Solo velas cerradas; el mes en curso no entra. Con pocos años, el promedio cambia
        mucho con un solo año.
      </p>
    </div>
  )
}

export function SeasonalityPanel() {
  const r = useSeasonality()
  if (r.status !== 'ok')
    return (
      <Note>
        {r.status === 'loading'
          ? 'Pidiendo la estacionalidad al gateway…'
          : 'Sin conexión con el gateway: no hay estacionalidad para mostrar.'}
      </Note>
    )
  return (
    <section
      aria-labelledby="seasonality-title"
      className="grid grid-cols-[minmax(0,1fr)] gap-4"
      data-seasonality
    >
      <header className="grid grid-cols-[minmax(0,1fr)] gap-1">
        <h2 id="seasonality-title" className="text-[14px] font-bold">
          Estacionalidad
        </h2>
        <p className="text-[11.5px] font-semibold tracking-[0.04em] text-muted-foreground uppercase">
          {r.data.label}
        </p>
      </header>
      <div className="grid grid-cols-[minmax(0,1fr)] gap-2">
        <h3 className="text-[12.5px] font-bold">
          Inventarios de la EIA contra los {r.data.eia.band_years} años anteriores
        </h3>
        <EiaBands series={r.data.eia.series} />
        <p className="text-[11px] text-muted-foreground">
          Fuente: {r.data.eia.source}. Valores oficiales tal cual; la banda y el promedio son un
          cálculo nuestro.
        </p>
      </div>
      <div className="grid grid-cols-[minmax(0,1fr)] gap-2">
        <h3 className="text-[12.5px] font-bold">Retornos mensuales</h3>
        <MonthlyHeatmap instruments={r.data.monthly.instruments} />
      </div>
    </section>
  )
}
