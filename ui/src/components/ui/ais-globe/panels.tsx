/**
 * Piezas del globo AIS (#1035): leyenda con filtros por categoría, ficha del buque elegido y avisos
 * de la fuente y de los pasos. Muestran lo que manda el motor tal cual; lo inferido y lo estimado
 * se dicen con esas palabras. Nada de esto es una señal de compra o venta.
 */
import type { ReactNode } from 'react'

import type { AisVessel, GatewayAisStatus, GatewayAisTrack } from '@/lib/ais-contracts'
import { ageText, dateTimeUtc, decimal } from '@/lib/format'
import { cn } from '@/lib/utils'

import {
  CATEGORY_STYLE,
  FILTERS,
  STATE_STYLE,
  UNCLASSIFIED,
  hullPoints,
  mix,
  styleOf,
  type Filter,
} from './styles'

const num = (n: number, d = 0) => decimal(n.toFixed(d))

export function Legend({
  counts,
  enabled,
  onToggle,
  onAll,
}: {
  counts: Record<Filter, number>
  enabled: ReadonlySet<Filter>
  onToggle: (f: Filter) => void
  onAll: (on: boolean) => void
}) {
  return (
    <div className="grid gap-1.5">
      <div className="flex items-center justify-between gap-2">
        <span className="text-[11px] font-bold tracking-[0.08em] text-muted-foreground uppercase">
          Categorías
        </span>
        <span className="flex gap-2 text-[11px]">
          <button
            type="button"
            className="text-muted-foreground hover:text-foreground"
            onClick={() => onAll(true)}
          >
            todas
          </button>
          <button
            type="button"
            className="text-muted-foreground hover:text-foreground"
            onClick={() => onAll(false)}
          >
            ninguna
          </button>
        </span>
      </div>
      <ul className="flex flex-wrap gap-1" aria-label="Filtrar buques por categoría">
        {FILTERS.map((f) => {
          const s = styleOf(f)
          const on = enabled.has(f)
          return (
            <li key={f}>
              <button
                type="button"
                aria-pressed={on}
                onClick={() => onToggle(f)}
                title={s.label}
                aria-label={`${s.label}: ${counts[f]} ${counts[f] === 1 ? 'buque' : 'buques'}`}
                className={cn(
                  'flex items-center gap-1.5 rounded-md border px-2 py-1 text-[11.5px] transition-colors',
                  on
                    ? 'border-border text-foreground'
                    : 'border-transparent text-muted-foreground/60 line-through',
                )}
              >
                <svg
                  aria-hidden
                  viewBox="0 0 14 14"
                  className="size-3.5 -rotate-45"
                  style={{ opacity: on ? 1 : 0.35 }}
                >
                  <polygon
                    points={hullPoints(14)}
                    fill={s.color}
                    stroke={mix(s.color, '#0b0f14', 0.6)}
                    strokeWidth={0.8}
                    strokeLinejoin="round"
                  />
                </svg>
                {s.short}
                <span className="text-muted-foreground tabular-nums">{counts[f]}</span>
              </button>
            </li>
          )
        })}
      </ul>
    </div>
  )
}

function Row({ k, children }: { k: string; children: ReactNode }) {
  return (
    <div className="grid grid-cols-[7.5rem_minmax(0,1fr)] gap-2 py-1">
      <dt className="text-muted-foreground">{k}</dt>
      <dd className="min-w-0">{children}</dd>
    </div>
  )
}

const Tag = ({ children }: { children: ReactNode }) => (
  <span className="ml-1 rounded border border-border px-1 text-[10.5px] tracking-wide text-muted-foreground uppercase">
    {children}
  </span>
)

export function ShipCard({
  v,
  track,
  trackState,
  now,
  onClose,
}: {
  v: AisVessel
  track: GatewayAisTrack | null
  trackState: 'loading' | 'ok' | 'error'
  now: number
  onClose: () => void
}) {
  const cat = v.category ? CATEGORY_STYLE[v.category] : UNCLASSIFIED
  const dims =
    v.length_m && v.beam_m
      ? `${num(v.length_m)} × ${num(v.beam_m)} m`
      : v.length_m
        ? `${num(v.length_m)} m de eslora`
        : 'no declarado'
  return (
    <section
      aria-label={`Ficha de ${v.name ?? `MMSI ${v.mmsi}`}`}
      className="grid gap-2 rounded-lg border border-border bg-card p-3 text-[12.5px]"
      data-ship-card
    >
      <header className="flex items-start justify-between gap-2">
        <div>
          <h4 className="text-[14px] leading-tight font-semibold">{v.name ?? `MMSI ${v.mmsi}`}</h4>
          <p className="flex items-center gap-1.5 text-muted-foreground">
            <span
              aria-hidden
              className="size-2.5 rounded-[3px]"
              style={{ background: cat.color }}
            />
            {cat.label}
            {v.confidence && <span>· confianza {v.confidence}</span>}
          </p>
        </div>
        <button
          type="button"
          onClick={onClose}
          className="rounded-md border border-border px-2 py-0.5 text-[11.5px] text-muted-foreground hover:text-foreground"
        >
          Cerrar
        </button>
      </header>
      <dl className="divide-y divide-border">
        <Row k="Desde">
          {trackState === 'loading' ? (
            'buscando…'
          ) : track?.origin ? (
            <>
              {track.origin.port.name}
              <Tag>inferido</Tag>
              <span className="block text-[11px] text-muted-foreground">
                quieto ahí por última vez el {dateTimeUtc(track.origin.seen_at, now)}
              </span>
            </>
          ) : (
            <span className="text-muted-foreground">desconocido (no está en lo guardado)</span>
          )}
        </Row>
        <Row k="Hacia">
          {v.destination ? (
            <>
              «{v.destination}» <Tag>declarado AIS</Tag>
              {track?.destination.port && (
                <span className="block text-[11px] text-muted-foreground">
                  reconocido como {track.destination.port.name} (por {track.destination.matched_by})
                </span>
              )}
            </>
          ) : (
            <span className="text-muted-foreground">sin destino declarado</span>
          )}
        </Row>
        <Row k="ETA">
          {v.eta ? (
            <>
              {dateTimeUtc(v.eta, now)} <Tag>declarada</Tag>
              <span className="block text-[11px] text-muted-foreground">
                AIS no manda el año: se supone el más cercano
              </span>
            </>
          ) : (
            <span className="text-muted-foreground">no declarada</span>
          )}
        </Row>
        {track?.predicted && (
          <Row k="Ruta">
            {num(track.predicted.distance_nm)} mn <Tag>estimada</Tag>
            {track.predicted.hours_at_current_sog !== null && (
              <span className="block text-[11px] text-muted-foreground">
                ~{num(track.predicted.hours_at_current_sog / 24, 1)} días a la velocidad actual
                (estimado)
              </span>
            )}
          </Row>
        )}
        <Row k="Tipo AIS">
          {v.ship_type}
          {v.category_basis && (
            <span className="block text-[11px] text-muted-foreground">{v.category_basis}</span>
          )}
        </Row>
        <Row k="MMSI / IMO">
          {v.mmsi} / {v.imo ?? 'sin IMO'}
        </Row>
        <Row k="Medidas">
          {dims}
          {v.draught && (
            <span className="text-muted-foreground"> · calado {num(v.draught, 1)} m</span>
          )}
        </Row>
        <Row k="Velocidad">
          {v.sog === null ? 'no disponible' : `${num(v.sog, 1)} nudos`}
          {v.heading !== null
            ? ` · proa ${v.heading}°`
            : v.cog !== null
              ? ` · rumbo ${num(v.cog)}°`
              : ' · sin rumbo'}
        </Row>
        <Row k="Última posición">
          {dateTimeUtc(v.available_at, now)}
          <span className="text-muted-foreground"> ({ageText(v.available_at, now)})</span>
        </Row>
      </dl>
      {trackState === 'error' && (
        <p role="status" className="text-[11.5px] text-muted-foreground">
          No se pudo pedir el trayecto al gateway.
        </p>
      )}
      <p className="text-[11px] text-muted-foreground">
        Lo pasado es lo guardado (cada ~15 min, con huecos). La ruta punteada es una estimación por
        carriles hechos a mano, no el plan del buque.
      </p>
    </section>
  )
}

/** Avisos: fuente caída o detenida y pasos que no están normales. */
export function Alerts({ status, now }: { status: GatewayAisStatus; now: number }) {
  const f = status.feed
  const lines: { tone: 'warn' | 'down'; text: string }[] = []
  const at = (iso: string) => dateTimeUtc(iso, now)
  if (!f.service_running) {
    lines.push({
      tone: 'down',
      text: f.last_computed_at
        ? `Servicio AIS detenido: último cálculo el ${at(f.last_computed_at)}. Lo que se ve es viejo.`
        : 'El servicio AIS todavía no calculó nada.',
    })
  } else if (f.down_since) {
    lines.push({
      tone: 'down',
      text: `Fuente AIS caída desde el ${at(f.down_since)}: AISStream no responde. Los buques muestran su última posición.`,
    })
  } else if (!f.last_message_at || now - Date.parse(f.last_message_at) > 20 * 60_000) {
    lines.push({
      tone: 'down',
      text: f.last_message_at
        ? `Sin mensajes de AIS desde el ${at(f.last_message_at)}.`
        : 'Todavía no llegó ningún mensaje de AIS.',
    })
  }
  for (const c of status.chokepoints) {
    const s = c.status
    if (!s || (s.state !== 'reducido' && s.state !== 'casi_cerrado')) continue
    const low =
      s.share_as_low !== null
        ? ` En ${num(s.share_as_low * s.baseline_windows)} de ${s.baseline_windows} días de referencia hubo tan pocos o menos.`
        : ''
    lines.push({
      tone: 'warn',
      text: `${c.name}: tránsito ${STATE_STYLE[s.state].label} según AIS — ${s.n_recent} buques en movimiento en ${s.window_hours} h frente a una mediana de ${num(s.baseline_median ?? 0, 1)}.${low} Es una estimación con incertidumbre (el AIS tiene huecos), no una confirmación.`,
    })
  }
  if (!lines.length) return null
  return (
    <ul role="status" aria-live="polite" className="grid gap-1" data-ais-alerts>
      {lines.map((l) => (
        <li
          key={l.text}
          className={cn(
            'rounded-md border px-2.5 py-1.5 text-[12px]',
            l.tone === 'down'
              ? 'border-[color-mix(in_oklab,var(--muted-foreground)_45%,transparent)] text-foreground'
              : 'border-[color-mix(in_oklab,var(--chart-down)_55%,transparent)] text-foreground',
          )}
        >
          {l.text}
        </li>
      ))}
    </ul>
  )
}
