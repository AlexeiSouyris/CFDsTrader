/**
 * Estudio de evento (#1038): el camino promedio del precio en las horas siguientes a la hora de
 * publicación de un dato, separado por el lado de la sorpresa, con su banda de percentiles y su
 * `n`. Todo lo calcula el motor (`gateway_event_study.v1`) con datos anteriores al fuera de
 * muestra; acá solo se dibuja. Descriptivo, no es una prueba de hipótesis.
 */
import { useState } from 'react'

import { Note } from '@/components/ui/seasonality-panel'
import type { EventGroup, EventStudyEntry } from '@/lib/analytics-contracts'
import { useEventStudy } from '@/lib/analytics-api'
import { dateUtc, signed } from '@/lib/format'

const SIDES = [
  { key: 'positive', color: 'var(--chart-up)' },
  { key: 'negative', color: 'var(--chart-down)' },
] as const

function PathChart({ pos, neg, hours }: { pos: EventGroup; neg: EventGroup; hours: number }) {
  const W = 640
  const H = 220
  const pad = 8
  // Escala de dibujo (solo posición en pantalla).
  const all = [pos, neg].flatMap((g) => [...g.low, ...g.high, ...g.mean].map(Number))
  if (all.length === 0) return null
  const lo = Math.min(0, ...all)
  const hi = Math.max(0, ...all)
  const x = (h: number) => pad + (h * (W - 2 * pad)) / hours
  const y = (v: number) => (hi === lo ? H / 2 : pad + ((hi - v) * (H - 2 * pad)) / (hi - lo))
  const pts = (vals: string[]) => vals.map((v, i) => `${x(i + 1)},${y(Number(v))}`)
  return (
    <svg
      viewBox={`0 0 ${W} ${H}`}
      role="img"
      aria-label="Camino del precio"
      className="h-auto w-full"
    >
      <line x1={pad} x2={W - pad} y1={y(0)} y2={y(0)} stroke="var(--chart-grid)" strokeWidth={1} />
      {SIDES.map(({ key, color }) => {
        const g = key === 'positive' ? pos : neg
        if (g.mean.length === 0) return null
        return (
          <g key={key} data-side={key}>
            <polygon
              points={[`${x(0)},${y(0)}`, ...pts(g.high), ...pts(g.low).reverse()].join(' ')}
              fill={color}
              fillOpacity={0.12}
            />
            <polyline
              points={[`${x(0)},${y(0)}`, ...pts(g.mean)].join(' ')}
              fill="none"
              stroke={color}
              strokeWidth={2}
            />
          </g>
        )
      })}
    </svg>
  )
}

function Summary({
  label,
  g,
  min,
  color,
}: {
  label: string
  g: EventGroup
  min: number
  color: string
}) {
  return (
    <li className="flex flex-wrap items-baseline gap-x-2">
      <span style={{ color }} aria-hidden>
        ━
      </span>
      <span className="font-semibold">{label}</span>
      <span className="tabular-nums">n = {g.n}</span>
      {g.mean.length > 0 ? (
        <span className="tabular-nums text-muted-foreground">
          promedio al final {signed(g.mean.at(-1) ?? '0', 3)} %
        </span>
      ) : (
        <span className="text-muted-foreground">
          {g.n === 0 ? 'sin eventos' : `menos de ${min} eventos: no se dibuja`}
        </span>
      )}
    </li>
  )
}

function StudyView({ s, hours, min }: { s: EventStudyEntry; hours: number; min: number }) {
  const [inst, setInst] = useState(s.results[0]?.instrument_id ?? '')
  const r = s.results.find((x) => x.instrument_id === inst) ?? s.results[0]
  if (r === undefined) return <Note>Sin instrumentos configurados.</Note>
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] gap-2">
      <label className="flex flex-wrap items-center gap-2 text-[12px]">
        <span className="font-semibold">Instrumento</span>
        <select
          value={r.instrument_id}
          onChange={(e) => setInst(e.target.value)}
          className="rounded border border-border bg-surface px-2 py-1"
        >
          {s.results.map((x) => (
            <option key={x.instrument_id} value={x.instrument_id}>
              {x.instrument_id}
            </option>
          ))}
        </select>
      </label>
      <PathChart pos={r.positive} neg={r.negative} hours={hours} />
      <ul className="grid grid-cols-[minmax(0,1fr)] gap-1 text-[12px]" data-event-groups>
        <Summary label={s.positive_label} g={r.positive} min={min} color="var(--chart-up)" />
        <Summary label={s.negative_label} g={r.negative} min={min} color="var(--chart-down)" />
      </ul>
    </div>
  )
}

export function EventStudyPanel() {
  const r = useEventStudy()
  const [id, setId] = useState<string | null>(null)
  if (r.status !== 'ok')
    return (
      <Note>
        {r.status === 'loading'
          ? 'Pidiendo el estudio de evento al gateway…'
          : 'Sin conexión con el gateway: no hay estudio de evento para mostrar.'}
      </Note>
    )
  const d = r.data
  const s = d.studies.find((x) => x.id === id) ?? d.studies[0]
  return (
    <section
      aria-labelledby="event-study-title"
      className="grid grid-cols-[minmax(0,1fr)] gap-3"
      data-event-study
    >
      <header className="grid grid-cols-[minmax(0,1fr)] gap-1">
        <h2 id="event-study-title" className="text-[14px] font-bold">
          Estudio de evento
        </h2>
        <p className="text-[11.5px] font-semibold tracking-[0.04em] text-muted-foreground uppercase">
          {d.label}
        </p>
      </header>
      {s === undefined ? (
        <Note>No hay tipos de evento configurados.</Note>
      ) : (
        <>
          <label className="flex flex-wrap items-center gap-2 text-[12px]">
            <span className="font-semibold">Publicación</span>
            <select
              value={s.id}
              onChange={(e) => setId(e.target.value)}
              className="min-w-0 max-w-full rounded border border-border bg-surface px-2 py-1"
            >
              {d.studies.map((x) => (
                <option key={x.id} value={x.id}>
                  {x.title}
                </option>
              ))}
            </select>
          </label>
          <StudyView key={s.id} s={s} hours={d.hours} min={d.min_events} />
        </>
      )}
      <p className="text-[11.5px] text-muted-foreground">
        Retorno en % desde el último cierre de 1h anterior a la hora de publicación, durante{' '}
        {d.hours} h: promedio (línea) y percentiles {d.band_low_pct} a {d.band_high_pct} (banda).
        Solo datos anteriores al {dateUtc(d.oos_from)} (el fuera de muestra no se toca). Con pocos
        eventos el promedio es ruido; no es una regla para operar.
      </p>
    </section>
  )
}
