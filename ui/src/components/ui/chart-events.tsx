/**
 * Línea de tiempo de eventos sobre el gráfico (#1034): una marca por vela con los eventos que se
 * publicaron mientras estaba abierta (FOMC, calendario, EIA, GDELT, noticias de la Fed y el BCE,
 * alertas de TradingView). Al tocarla, una ventana con el contexto: título, dato contra
 * pronóstico y sorpresa, la fuente y el movimiento del precio en velas cerradas, todo como lo
 * manda el motor (`gateway_chart_events.v1`). El menú "Eventos" prende o apaga cada tipo.
 *
 * Solo presentación: la UI no calcula sorpresas ni movimientos. Contexto, no señal.
 */
import { CalendarClock } from 'lucide-react'
import { useId, useRef, useState } from 'react'

import { Floating } from '@/components/ui/floating'
import { ViewportLive } from '@/components/ui/chart-nav-bar'
import type { Viewport } from '@/components/ui/chart-nav'
import { EVENT_KINDS, kindInfo, type EventGroup, type EventKindState } from '@/lib/chart-events'
import type {
  ChartEvent,
  ChartEventMacro,
  ChartEventMove,
  ChartEventSurprise,
  GatewayChartEvents,
} from '@/lib/chart-events-contracts'
import { useDismiss } from '@/lib/floating'
import { dateTimeUtc, decimal } from '@/lib/format'
import type { Remote } from '@/lib/liquidity-api'
import { cn } from '@/lib/utils'

const MARK = 18

/** Las marcas arriba del panel de precio; siguen al desplazamiento y al zoom en cada cuadro. */
export function ChartEventsStrip({
  vp,
  groups,
  plotW,
  top,
}: {
  vp: Viewport
  groups: EventGroup[]
  plotW: number
  top: number
}) {
  const [open, setOpen] = useState<number | null>(null)
  const anchor = useRef<HTMLButtonElement | null>(null)
  const panelRef = useRef<HTMLDivElement>(null)
  const panelId = useId()
  useDismiss(open !== null, () => setOpen(null), [anchor, panelRef], anchor)
  const openGroup = groups.find((g) => g.index === open)
  if (groups.length === 0) return null
  return (
    <div
      data-chart-events
      className="pointer-events-none absolute inset-x-0 z-10"
      style={{ top: top + 2, height: MARK }}
    >
      <ViewportLive vp={vp}>
        {(m) =>
          groups.map((g) => {
            const x = m.x(g.index)
            if (x < MARK / 2 || x > plotW - MARK / 2) return null
            const first = kindInfo(g.events[0].kind)
            const label = `${g.events.length === 1 ? g.events[0].title : `${g.events.length} eventos`} · ${dateTimeUtc(g.events[0].available_at)}`
            return (
              <button
                key={g.index}
                ref={(el) => {
                  if (g.index === open) anchor.current = el
                }}
                type="button"
                data-event-mark={g.events.map((e) => e.kind).join(' ')}
                aria-label={`Evento: ${label}`}
                aria-expanded={g.index === open}
                aria-controls={g.index === open ? panelId : undefined}
                title={label}
                onClick={(e) => {
                  anchor.current = e.currentTarget
                  setOpen((o) => (o === g.index ? null : g.index))
                }}
                className={cn(
                  'pointer-events-auto absolute top-0 grid place-items-center rounded-full border text-[9.5px] leading-none font-bold shadow-sm focus-visible:outline-2 focus-visible:outline-ring',
                  'border-border bg-background/90 text-foreground hover:bg-foreground hover:text-background',
                  g.index === open && 'bg-foreground text-background',
                )}
                style={{ left: x - MARK / 2, width: MARK, height: MARK }}
              >
                {g.events.length > 1 ? g.events.length : first.glyph}
              </button>
            )
          })
        }
      </ViewportLive>
      {openGroup && (
        <Floating
          anchor={anchor}
          panelRef={panelRef}
          id={panelId}
          role="dialog"
          aria-label="Eventos de esta vela"
          className="max-h-[70vh] w-80 max-w-[calc(100vw-1rem)] overflow-y-auto rounded-2xl panel-raised p-3 text-left"
        >
          <ul className="grid gap-3">
            {openGroup.events.map((e) => (
              <li key={e.id}>
                <EventDetail event={e} />
              </li>
            ))}
          </ul>
          <p className="mt-3 text-[10.5px] leading-snug text-muted-foreground">
            Cada evento va en su hora de publicación. Contexto, no señal: no predice el precio.
          </p>
        </Floating>
      )}
    </div>
  )
}

const UNIT: Record<ChartEventSurprise['unit'], string> = {
  percent: ' %',
  thousands: ' mil',
  millions: ' M',
  billions: ' mil M',
  trillions: ' B',
  level: '',
}

const NO_SURPRISE: Record<NonNullable<ChartEventMacro['no_surprise_reason']>, string> = {
  unmapped: 'Sin dato oficial para comparar en esta serie.',
  no_consensus: 'No había pronóstico visto antes de la hora.',
  no_forecast_value: 'El pronóstico no era un número.',
  no_actual: 'Todavía no se leyó el dato oficial.',
  ambiguous_actual: 'Hay más de un dato oficial a esa hora: no se elige uno.',
  no_previous: 'Falta el mes anterior para calcular la variación.',
  zero_previous: 'El mes anterior vale 0: no hay variación.',
  unit_mismatch: 'El pronóstico y el dato oficial no están en la misma unidad.',
  previous_unit_mismatch: 'El mes anterior está en otra unidad.',
}

const signed = (d: string) => (d.startsWith('-') || d === '0' ? decimal(d) : `+${decimal(d)}`)

function EventDetail({ event: e }: { event: ChartEvent }) {
  const kind = kindInfo(e.kind)
  return (
    <article data-event-detail={e.kind} className="grid gap-1.5 text-[12.5px]">
      <p className="text-[10.5px] font-bold tracking-[0.1em] text-muted-foreground uppercase">
        {kind.label} · {dateTimeUtc(e.available_at)}
      </p>
      <p className="leading-snug font-semibold text-foreground">{e.title}</p>
      {e.detail && <p className="text-[11.5px] text-muted-foreground">{e.detail}</p>}
      {e.macro && <MacroDetail macro={e.macro} />}
      {e.move && <MoveDetail move={e.move} />}
      <p className="flex flex-wrap gap-x-3 gap-y-1 text-[11.5px]">
        {e.source_url ? (
          <a
            href={e.source_url}
            target="_blank"
            rel="noopener noreferrer"
            className="text-foreground underline underline-offset-2"
          >
            Fuente: {e.source}
          </a>
        ) : (
          <span className="text-muted-foreground">Fuente: {e.source}</span>
        )}
        <a href={`#${kind.view.hash}`} className="text-foreground underline underline-offset-2">
          {kind.view.label}
        </a>
      </p>
    </article>
  )
}

function MacroDetail({ macro: m }: { macro: ChartEventMacro }) {
  const s = m.surprise
  return (
    <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-0.5 text-[11.5px]">
      <dt className="text-muted-foreground">Pronóstico</dt>
      <dd>{m.forecast_raw ?? '—'}</dd>
      <dt className="text-muted-foreground">Anterior</dt>
      <dd>{m.previous_raw ?? '—'}</dd>
      {s ? (
        <>
          <dt className="text-muted-foreground">Dato oficial</dt>
          <dd>
            {decimal(s.actual)}
            {UNIT[s.unit]} <span className="text-muted-foreground">({s.reference_period})</span>
          </dd>
          <dt className="text-muted-foreground">Sorpresa</dt>
          <dd data-surprise className="font-semibold">
            {signed(s.surprise)}
            {s.unit === 'percent' ? ' pp' : UNIT[s.unit]}
            <span className="font-normal text-muted-foreground">
              {' '}
              (dato − pronóstico {decimal(s.consensus)})
            </span>
          </dd>
        </>
      ) : (
        <>
          <dt className="text-muted-foreground">Sorpresa</dt>
          <dd className="text-muted-foreground">
            {m.no_surprise_reason ? NO_SURPRISE[m.no_surprise_reason] : '—'}
          </dd>
        </>
      )}
    </dl>
  )
}

function MoveDetail({ move }: { move: ChartEventMove }) {
  return (
    <div data-event-move className="text-[11.5px]">
      <p className="text-muted-foreground">
        Precio después, en velas cerradas (desde {decimal(move.reference_close)} al{' '}
        {dateTimeUtc(move.reference_end)}):
      </p>
      {move.after.length === 0 ? (
        <p className="text-muted-foreground">Todavía no cerró ninguna vela después.</p>
      ) : (
        <ul className="flex flex-wrap gap-x-3">
          {move.after.map((a) => (
            <li key={a.bars}>
              {a.bars} {a.bars === 1 ? 'vela' : 'velas'}:{' '}
              <span
                className={cn(
                  'font-semibold tabular-nums',
                  a.change.startsWith('-')
                    ? 'text-[var(--chart-down)]'
                    : a.change !== '0' && 'text-[var(--chart-up)]',
                )}
              >
                {signed(a.change)} ({signed(a.change_pct)} %)
              </span>
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}

/** El menú "Eventos": prende o apaga cada tipo (para todos los gráficos de la página). */
export function ChartEventsMenu({
  kinds,
  onToggle,
  remote,
}: {
  kinds: EventKindState
  onToggle: (id: (typeof EVENT_KINDS)[number]['id'], on: boolean) => void
  remote: Remote<GatewayChartEvents>
}) {
  const [open, setOpen] = useState(false)
  const ref = useRef<HTMLButtonElement>(null)
  const panelRef = useRef<HTMLDivElement>(null)
  const panelId = useId()
  useDismiss(open, () => setOpen(false), [ref, panelRef], ref)
  const data = remote.status === 'ok' ? remote.data : null
  const count = (id: string) => data?.events.filter((e) => e.kind === id).length ?? 0
  const on = EVENT_KINDS.filter((k) => kinds[k.id]).length
  return (
    <>
      <button
        ref={ref}
        type="button"
        aria-expanded={open}
        aria-controls={panelId}
        onClick={() => setOpen((o) => !o)}
        className={cn(
          'inline-flex h-8 items-center gap-1.5 rounded-full border border-border bg-background/60 px-3 text-[12px] font-bold text-muted-foreground transition-colors hover:text-foreground focus-visible:outline-2 focus-visible:outline-ring',
          open && 'text-foreground',
        )}
      >
        <CalendarClock className="size-3.5" aria-hidden />
        Eventos
        <span className="rounded-full bg-foreground/10 px-1.5 text-[10.5px] tabular-nums">
          {on}
        </span>
      </button>
      {open && (
        <Floating
          anchor={ref}
          panelRef={panelRef}
          align="end"
          id={panelId}
          role="dialog"
          aria-label="Eventos sobre el gráfico"
          className="w-72 max-w-[calc(100vw-1rem)] rounded-2xl panel-raised p-3 text-left"
        >
          <p className="mb-2 text-[11.5px] leading-snug text-muted-foreground">
            Cada evento se marca en la vela en que se publicó, nunca antes. Tocá una marca para ver
            el contexto. Contexto, no señal.
          </p>
          {remote.status === 'error' && (
            <p role="status" className="mb-2 text-[11.5px] text-muted-foreground">
              Sin eventos: el gateway no respondió.
            </p>
          )}
          {data?.truncated && (
            <p role="status" className="mb-2 text-[11.5px] text-muted-foreground">
              Hay más eventos que el tope: se ven los más nuevos.
            </p>
          )}
          <ul className="grid gap-1">
            {EVENT_KINDS.map((k) => (
              <li key={k.id} className="flex items-center gap-2 text-[12.5px]">
                <input
                  id={`${panelId}-${k.id}`}
                  type="checkbox"
                  checked={kinds[k.id]}
                  onChange={(e) => onToggle(k.id, e.target.checked)}
                  className="size-4 accent-[var(--primary)]"
                />
                <label htmlFor={`${panelId}-${k.id}`} className="flex-1">
                  <span
                    aria-hidden
                    className="mr-1.5 inline-grid size-4 place-items-center rounded-full border border-border text-[9px] font-bold"
                  >
                    {k.glyph}
                  </span>
                  {k.label}
                </label>
                {data && (
                  <span className="text-[11px] text-muted-foreground tabular-nums">
                    {count(k.id)}
                  </span>
                )}
              </li>
            ))}
          </ul>
        </Floating>
      )}
    </>
  )
}
