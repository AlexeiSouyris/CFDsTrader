/**
 * Buques de energía y pasos estrechos en el globo (#903). Hoy no hay datos en vivo: las fuentes
 * (IMF PortWatch, eventos de GDELT y AIS) son la propuesta del ADR 0022 y esperan la aprobación del
 * dueño. Hasta entonces:
 * - las rutas son de EJEMPLO, marcadas como tales (no son viajes reales);
 * - los pasos estrechos están en su lugar (es geografía), pero sin cifras: la tabla dice "sin datos".
 * Cuando el motor sirva esos datos, este panel los mostrará tal cual; la UI no calcula nada.
 */
import { useState } from 'react'

import { ExampleNotice } from '@/components/ui/data-honesty'
import { RouteGlobe, type Place } from '@/components/ui/route-globe'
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

/** Pasos estrechos de energía (ADR 0022 §2). Ubicación aproximada, solo para marcarlos. */
const CHOKEPOINTS: readonly Place[] = [
  { name: 'Estrecho de Ormuz', lon: 56.4, lat: 26.6, note: NO_DATA },
  { name: 'Bab el-Mandeb', lon: 43.4, lat: 12.6, note: NO_DATA },
  { name: 'Canal de Suez y oleoducto SUMED', lon: 32.4, lat: 30.4, note: NO_DATA },
  { name: 'Estrecho de Malaca', lon: 101.4, lat: 2.6, note: NO_DATA },
  { name: 'Canal de Panamá', lon: -79.7, lat: 9.1, note: NO_DATA },
  { name: 'Bósforo', lon: 29.05, lat: 41.1, note: NO_DATA },
  { name: 'Cabo de Buena Esperanza', lon: 18.5, lat: -34.4, note: NO_DATA },
  { name: 'Estrecho de Dover', lon: 1.45, lat: 51.0, note: NO_DATA },
]

export function EnergyRoutes({ motion }: { motion?: 'full' | 'reduced' }) {
  const [id, setId] = useState(HUBS[0].id)
  const hub = HUBS.find((h) => h.id === id) ?? HUBS[0]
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
        Ejemplo, no son datos reales: las rutas son inventadas para mostrar el globo. Los pasos
        estrechos están en su lugar, pero sin cifras. Las fuentes (IMF PortWatch, GDELT y AIS, ADR
        0022) esperan la aprobación del dueño.
      </ExampleNotice>
      <div className="grid items-start gap-4 lg:grid-cols-[minmax(0,26rem)_minmax(0,1fr)]">
        <div className="mx-auto w-full max-w-[26rem]">
          <RouteGlobe
            hub={hub.hub}
            places={hub.places}
            hotspots={CHOKEPOINTS}
            motion={motion}
            label={`Globo de ejemplo con rutas desde ${hub.hub.name} y los pasos estrechos de energía, no son datos reales`}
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
                  Eventos de conflicto cerca
                  <span className="block font-normal">GDELT, 7 días</span>
                </th>
              </tr>
            </thead>
            <tbody className="divide-y divide-border">
              {CHOKEPOINTS.map((c) => (
                <tr key={c.name} data-chokepoint={c.name}>
                  <th scope="row" className="py-1.5 pr-2 text-left font-semibold">
                    {c.name}
                  </th>
                  <td className="py-1.5 pr-2 text-right text-muted-foreground">sin datos</td>
                  <td className="py-1.5 text-right text-muted-foreground">sin datos</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
      <p className="text-[11px] text-muted-foreground">
        Cuando lleguen datos reales: PortWatch se publica los martes con una semana de atraso y se
        revisa; el AIS no distingue crudo, GNL ni GLP (solo «buque tanque»), tiene huecos en mar
        abierto y no ve buques con el AIS apagado. Son contexto con incertidumbre, no una señal de
        compra o venta.
      </p>
    </section>
  )
}
