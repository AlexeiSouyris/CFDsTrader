/**
 * Buques de energía y pasos estrechos en el globo (#903, #999).
 * - Los pasos estrechos muestran datos reales del motor (`GET /api/v1/chokepoints`,
 *   `gateway_chokepoints.v1`, ADR 0022): buques tanque por día de IMF PortWatch y eventos de
 *   conflicto de GDELT en los países ribereños. Sin datos, la tabla dice "sin datos".
 * - Los puntos verdes son buques tanque reales cerca de los pasos (`GET /api/v1/vessels`,
 *   `gateway_vessels.v1`, AISStream, #1016): la última posición de cada uno en la última hora.
 * - Las rutas siguen siendo de EJEMPLO, marcadas como tales: no son viajes reales.
 * La UI no calcula nada: muestra el último día que manda el motor, tal cual.
 */
import { useState } from 'react'

import { ExampleNotice } from '@/components/ui/data-honesty'
import { RouteGlobe, type Place } from '@/components/ui/route-globe'
import { useChokepoints, useVessels } from '@/lib/chokepoints-api'
import type { ChokepointData, GatewayChokepoints, VesselData } from '@/lib/chokepoints-contracts'
import { dateTimeUtc, dateUtc, decimal } from '@/lib/format'
import { cn } from '@/lib/utils'

type Hub = { id: string; label: string; cargo: string; hub: Place; places: readonly Place[] }

const EXAMPLE = 'ruta de ejemplo, no es un viaje real'

/** Rutas ilustrativas, inventadas para mostrar el diseño (no son datos del motor). */
const HUBS: readonly Hub[] = [
  {
    id: 'ras-tanura',
    label: 'Ras Tanura',
    cargo: 'crudo',
    hub: { name: 'Ras Tanura (Arabia Saudita)', lon: 50.16, lat: 26.64 },
    places: [
      { name: 'Ningbo (China)', lon: 121.85, lat: 29.93, note: EXAMPLE },
      { name: 'Ulsan (Corea del Sur)', lon: 129.38, lat: 35.5, note: EXAMPLE },
      { name: 'Chiba (Japón)', lon: 140.1, lat: 35.6, note: EXAMPLE },
      { name: 'Jamnagar (India)', lon: 69.86, lat: 22.47, note: EXAMPLE },
      { name: 'Róterdam (Países Bajos)', lon: 4.05, lat: 51.95, note: EXAMPLE },
    ],
  },
  {
    id: 'sabine-pass',
    label: 'Sabine Pass',
    cargo: 'GNL',
    hub: { name: 'Sabine Pass (EE. UU.)', lon: -93.87, lat: 29.73 },
    places: [
      { name: 'Róterdam (Países Bajos)', lon: 4.05, lat: 51.95, note: EXAMPLE },
      { name: 'Dunkerque (Francia)', lon: 2.2, lat: 51.05, note: EXAMPLE },
      { name: 'Isle of Grain (Reino Unido)', lon: 0.7, lat: 51.45, note: EXAMPLE },
      { name: 'Tokio (Japón)', lon: 139.8, lat: 35.5, note: EXAMPLE },
      { name: 'Incheon (Corea del Sur)', lon: 126.6, lat: 37.45, note: EXAMPLE },
    ],
  },
]

const NO_DATA = 'paso estrecho de energía, sin datos todavía'

/** Dónde están los pasos (geografía, no datos), para el globo cuando el gateway no responde. */
const FALLBACK: readonly Place[] = [
  { name: 'Estrecho de Ormuz', lon: 56.4, lat: 26.6, note: NO_DATA },
  { name: 'Bab el-Mandeb', lon: 43.4, lat: 12.6, note: NO_DATA },
  { name: 'Canal de Suez', lon: 32.4, lat: 30.4, note: NO_DATA },
  { name: 'Estrecho de Malaca', lon: 101.4, lat: 2.6, note: NO_DATA },
  { name: 'Canal de Panamá', lon: -79.7, lat: 9.1, note: NO_DATA },
  { name: 'Bósforo', lon: 29.05, lat: 41.1, note: NO_DATA },
  { name: 'Cabo de Buena Esperanza', lon: 18.5, lat: -34.4, note: NO_DATA },
  { name: 'Estrecho de Dover', lon: 1.45, lat: 51.0, note: NO_DATA },
]

const int = (n: number) => decimal(String(n))
const day = (d: string) => dateUtc(`${d}T00:00:00Z`)

/** El último día que mandó el motor (vienen del más viejo al más nuevo). */
const lastDay = (c: ChokepointData) => (c.days.length > 0 ? c.days[c.days.length - 1] : null)

function hotspot(c: ChokepointData): Place {
  const d = lastDay(c)
  return {
    name: c.name,
    lon: c.lon,
    lat: c.lat,
    note: d ? `${int(d.n_tanker)} buques tanque el ${day(d.date)} (IMF PortWatch)` : NO_DATA,
  }
}

function vesselPlace(v: VesselData): Place {
  const speed = v.sog === null ? null : `${decimal(String(v.sog))} nudos`
  const dest = v.destination ? `destino declarado ${v.destination}` : null
  return {
    name: v.name ?? `MMSI ${v.mmsi}`,
    lon: v.lon,
    lat: v.lat,
    note: [`buque tanque · ${dateTimeUtc(v.available_at)}`, speed, dest]
      .filter(Boolean)
      .join(' · '),
  }
}

function Status({ remote }: { remote: ReturnType<typeof useChokepoints> }) {
  const text =
    remote.status === 'loading'
      ? 'Pidiendo los pasos estrechos al gateway…'
      : remote.status !== 'ok'
        ? 'Sin conexión con el gateway: los pasos estrechos están en su lugar, sin cifras.'
        : remote.data.chokepoints.some((c) => c.days.length > 0 || c.conflict)
          ? null
          : 'El gateway todavía no tiene datos de los pasos estrechos guardados.'
  return text ? (
    <p role="status" className="text-[12.5px] text-muted-foreground">
      {text}
    </p>
  ) : null
}

function Rows({ data }: { data: GatewayChokepoints | null }) {
  if (data === null) {
    return FALLBACK.map((c) => (
      <tr key={c.name} data-chokepoint={c.name}>
        <th scope="row" className="py-1.5 pr-2 text-left font-semibold">
          {c.name}
        </th>
        <td className="py-1.5 pr-2 text-right text-muted-foreground">sin datos</td>
        <td className="py-1.5 text-right text-muted-foreground">sin datos</td>
      </tr>
    ))
  }
  return data.chokepoints.map((c) => {
    const d = lastDay(c)
    return (
      <tr key={c.chokepoint_id} data-chokepoint={c.name}>
        <th scope="row" className="py-1.5 pr-2 text-left font-semibold">
          {c.name}
        </th>
        {d ? (
          <td className="py-1.5 pr-2 text-right" data-has-data>
            {int(d.n_tanker)}
            <span className="block text-[11px] text-muted-foreground">
              el {day(d.date)} · leído el {dateTimeUtc(d.available_at)}
            </span>
          </td>
        ) : (
          <td className="py-1.5 pr-2 text-right text-muted-foreground">sin datos</td>
        )}
        {c.conflict ? (
          <td className="py-1.5 text-right" data-has-data>
            {int(c.conflict.n_events)}
            <span className="block text-[11px] text-muted-foreground">
              {c.conflict.window_days} días al {dateTimeUtc(c.conflict.computed_at)}
            </span>
          </td>
        ) : (
          <td className="py-1.5 text-right text-muted-foreground">sin datos</td>
        )}
      </tr>
    )
  })
}

export function EnergyRoutes({ motion }: { motion?: 'full' | 'reduced' }) {
  const [id, setId] = useState(HUBS[0].id)
  const hub = HUBS.find((h) => h.id === id) ?? HUBS[0]
  const remote = useChokepoints()
  const data = remote.status === 'ok' ? remote.data : null
  const hotspots = data ? data.chokepoints.map(hotspot) : FALLBACK
  const ships = useVessels()
  const vessels = ships.status === 'ok' ? ships.data.vessels.map(vesselPlace) : []
  return (
    <section aria-labelledby="energy-routes-title" className="grid gap-3" data-energy-routes>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3
          id="energy-routes-title"
          className="text-[11px] font-bold tracking-[0.08em] text-muted-foreground uppercase"
        >
          Buques de energía y pasos estrechos
        </h3>
        <div
          role="group"
          aria-label="Puerto de carga de las rutas de ejemplo"
          className="flex gap-1"
        >
          {HUBS.map((h) => (
            <button
              key={h.id}
              type="button"
              aria-pressed={h.id === id}
              onClick={() => setId(h.id)}
              className={cn(
                'rounded-md border px-2 py-1 text-[11.5px] font-semibold transition-colors',
                h.id === id
                  ? 'border-primary text-foreground'
                  : 'border-border text-muted-foreground hover:text-foreground',
              )}
            >
              {h.label} <span className="font-normal text-muted-foreground">· {h.cargo}</span>
            </button>
          ))}
        </div>
      </div>
      <ExampleNotice>
        Las rutas son de ejemplo, inventadas para mostrar el globo: no son viajes reales. Los puntos
        verdes (buques tanque por AIS) y las cifras de los pasos estrechos, en cambio, son datos
        reales del motor.
      </ExampleNotice>
      <Status remote={remote} />
      <div className="grid items-start gap-4 lg:grid-cols-[minmax(0,26rem)_minmax(0,1fr)]">
        <div className="mx-auto w-full max-w-[26rem]">
          <RouteGlobe
            hub={hub.hub}
            places={hub.places}
            hotspots={hotspots}
            vessels={vessels}
            motion={motion}
            label={`Globo con rutas de ejemplo desde ${hub.hub.name}, que no son viajes reales, y los pasos estrechos de energía`}
          />
          <p className="mt-1 flex flex-wrap justify-center gap-x-3 text-[11px] text-muted-foreground">
            <span>
              <span aria-hidden className="text-[var(--primary)]">
                ●
              </span>{' '}
              puerto de carga
            </span>
            <span>
              <span aria-hidden className="text-[var(--info)]">
                —
              </span>{' '}
              ruta de ejemplo
            </span>
            <span>
              <span aria-hidden className="text-[var(--chart-down)]">
                ◇
              </span>{' '}
              paso estrecho
            </span>
            <span>
              <span aria-hidden className="text-[var(--chart-up)]">
                •
              </span>{' '}
              buque tanque (AIS)
            </span>
          </p>
        </div>
        <div className="overflow-x-auto">
          <table className="w-full min-w-[30rem] text-[12.5px] tabular-nums">
            <caption className="sr-only">Pasos estrechos de energía y sus datos</caption>
            <thead>
              <tr className="text-left text-[11px] text-muted-foreground">
                <th scope="col" className="py-1 pr-2 font-semibold">
                  Paso estrecho
                </th>
                <th scope="col" className="py-1 pr-2 text-right font-semibold">
                  Buques tanque por día
                  <span className="block font-normal">IMF PortWatch, semanal</span>
                </th>
                <th scope="col" className="py-1 text-right font-semibold">
                  Eventos de conflicto en países ribereños
                  <span className="block font-normal">GDELT</span>
                </th>
              </tr>
            </thead>
            <tbody className="divide-y divide-border">
              <Rows data={data} />
            </tbody>
          </table>
        </div>
      </div>
      <p className="text-[11px] text-muted-foreground">
        PortWatch se publica los martes con una semana de atraso y se revisa; cuenta buques tanque
        sin distinguir crudo, GNL ni GLP. GDELT no guarda coordenadas: un evento cuenta si pasó en
        un país ribereño del paso, aunque sea lejos del agua. Son contexto con incertidumbre, no una
        señal de compra o venta.
        {ships.status === 'ok'
          ? ` Buques: ${ships.data.vessels.length} buques tanque vistos en los últimos ${ships.data.window_minutes} minutos cerca de los pasos (la última posición de cada uno, al ${dateTimeUtc(ships.data.as_of)}). El AIS tiene huecos y no ve buques con el equipo apagado.`
          : ' Buques: sin conexión con el gateway.'}
        {data
          ? ` Fuentes: ${data.sources.transits}; ${data.sources.conflict}${ships.status === 'ok' ? `; ${ships.data.source}` : ''}.`
          : null}
      </p>
    </section>
  )
}
