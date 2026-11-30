/**
 * Rutas de buques de energía en el globo (#903). Hoy no hay datos en vivo: la fuente (AIS) es la
 * propuesta del ADR 0022 y espera la aprobación del dueño. Hasta entonces se muestran rutas de
 * EJEMPLO, marcadas como tales: no son posiciones ni viajes reales. Cuando el motor tenga la ruta
 * de buques, este panel la mostrará tal cual; la UI no calcula nada.
 */
import { useState } from 'react'

import { ExampleNotice } from '@/components/ui/data-honesty'
import { RouteGlobe, type Place } from '@/components/ui/route-globe'
import { cn } from '@/lib/utils'

type Hub = { id: string; label: string; cargo: string; hub: Place; places: readonly Place[] }

/** Rutas ilustrativas, inventadas para mostrar el diseño (no son datos del motor). */
const HUBS: readonly Hub[] = [
  {
    id: 'ras-tanura',
    label: 'Ras Tanura',
    cargo: 'crudo',
    hub: { name: 'Ras Tanura (Arabia Saudita)', lon: 50.16, lat: 26.64 },
    places: [
      { name: 'Ningbo (China)', lon: 121.85, lat: 29.93, note: 'ejemplo de ruta' },
      { name: 'Ulsan (Corea del Sur)', lon: 129.38, lat: 35.5, note: 'ejemplo de ruta' },
      { name: 'Chiba (Japón)', lon: 140.1, lat: 35.6, note: 'ejemplo de ruta' },
      { name: 'Jamnagar (India)', lon: 69.86, lat: 22.47, note: 'ejemplo de ruta' },
      { name: 'Róterdam (Países Bajos)', lon: 4.05, lat: 51.95, note: 'ejemplo de ruta' },
    ],
  },
  {
    id: 'sabine-pass',
    label: 'Sabine Pass',
    cargo: 'GNL',
    hub: { name: 'Sabine Pass (EE. UU.)', lon: -93.87, lat: 29.73 },
    places: [
      { name: 'Róterdam (Países Bajos)', lon: 4.05, lat: 51.95, note: 'ejemplo de ruta' },
      { name: 'Dunkerque (Francia)', lon: 2.2, lat: 51.05, note: 'ejemplo de ruta' },
      { name: 'Isle of Grain (Reino Unido)', lon: 0.7, lat: 51.45, note: 'ejemplo de ruta' },
      { name: 'Tokio (Japón)', lon: 139.8, lat: 35.5, note: 'ejemplo de ruta' },
      { name: 'Incheon (Corea del Sur)', lon: 126.6, lat: 37.45, note: 'ejemplo de ruta' },
    ],
  },
]

export function EnergyRoutes({ motion }: { motion?: 'full' | 'reduced' }) {
  const [id, setId] = useState(HUBS[0].id)
  const hub = HUBS.find((h) => h.id === id) ?? HUBS[0]
  return (
    <section aria-labelledby="energy-routes-title" className="grid gap-2" data-energy-routes>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3
          id="energy-routes-title"
          className="text-[11px] font-bold tracking-[0.08em] text-muted-foreground uppercase"
        >
          Rutas de buques de energía
        </h3>
        <div role="group" aria-label="Puerto de carga" className="flex gap-1">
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
        Ejemplo, no son datos reales: rutas inventadas para mostrar el globo. Todavía no hay
        posiciones de buques en vivo; la fuente (AIS, ADR 0022) espera la aprobación del dueño.
      </ExampleNotice>
      <div className="mx-auto w-full max-w-[26rem]">
        <RouteGlobe
          hub={hub.hub}
          places={hub.places}
          motion={motion}
          label={`Globo de ejemplo con rutas desde ${hub.hub.name}, no son datos reales`}
        />
      </div>
      <p className="text-[11px] text-muted-foreground">
        Con datos reales, el AIS no distingue crudo, GNL ni GLP (solo «buque tanque»), tiene huecos
        en mar abierto y no ve buques con el AIS apagado. Es contexto, no una señal de compra o
        venta.
      </p>
    </section>
  )
}
