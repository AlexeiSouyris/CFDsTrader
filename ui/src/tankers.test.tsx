import { render, screen, within } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { TankersPanel } from '@/components/ui/tankers-panel'
import type { GatewayTankers, TankerData } from '@/lib/tankers-contracts'

const VLCC: TankerData = {
  mmsi: '538000001',
  imo: 9123456,
  name: 'TEST VLCC',
  category: 'tanker_crude',
  lat: 25.9,
  lon: 56.6,
  zone_id: 'chokepoint6',
  position_at: '2026-12-01T11:20:00Z',
  load_state: 'laden',
  reason: null,
  warning: null,
  size_class: 'VLCC',
  load_fraction: 0.9,
  cargo_t: 250000,
  barrels_low: 1700000,
  barrels_high: 1900000,
  basis: 'class',
  stationary_since: '2026-11-22T11:00:00Z',
  floating_storage: true,
  sanction_list_at: '2026-11-23T17:32:46Z',
  sanction_name: 'TEST VLCC',
  sanction_programs: 'IRAN',
}

/** Respuesta inventada con la forma de `gateway_tankers.v1` (no son datos reales). */
const TANKERS: GatewayTankers = {
  as_of: '2026-12-01T12:00:00Z',
  computed_at: '2026-12-01T11:30:00Z',
  max_age_minutes: 180,
  source: 'AISStream.io; carga estimada por calado (adaptado de Tanker Tracker, MIT)',
  summary: {
    vessels: 2,
    laden: 1,
    partly_laden: 0,
    ballast: 0,
    unknown: 1,
    cargo_t: 250000,
    floating_storage: 1,
    sanctioned: 1,
  },
  vessels: [
    VLCC,
    {
      ...VLCC,
      mmsi: '538000002',
      name: null,
      load_state: 'unknown',
      reason: 'amarrado: puede estar cargando o descargando',
      cargo_t: null,
      barrels_low: null,
      barrels_high: null,
      floating_storage: false,
      stationary_since: null,
      sanction_list_at: null,
      sanction_name: null,
      sanction_programs: null,
    },
  ],
}

const answer = (status: number, body: unknown) =>
  vi.fn(async () =>
    status === 200
      ? new Response(JSON.stringify(body), { status })
      : new Response('error', { status }),
  ) as unknown as typeof fetch

afterEach(() => vi.unstubAllGlobals())

describe('Buques tanque con carga estimada (#1049)', () => {
  it('muestra el resumen del gateway, el almacenamiento flotante y la lista de sanciones', async () => {
    const fetch = answer(200, TANKERS)
    vi.stubGlobal('fetch', fetch)
    const { container } = render(<TankersPanel />)
    const floating = await screen.findByRole('table', { name: /almacenamiento flotante/ })
    const row = within(floating).getByRole('row', { name: /TEST VLCC/ })
    expect(row).toHaveTextContent('cargado')
    expect(row).toHaveTextContent('250.000 t')
    expect(row).toHaveTextContent('1.700.000–1.900.000 barriles')
    const sanctioned = screen.getByRole('table', { name: /lista SDN de OFAC/ })
    expect(within(sanctioned).getByRole('row', { name: /TEST VLCC/ })).toHaveTextContent('IRAN')
    expect(within(floating).queryByRole('row', { name: /538000002/ })).toBeNull()
    const text = container.textContent ?? ''
    expect(text).toContain('estimación, no una medición')
    expect(text).toContain('no una señal')
    expect(text).toContain('Tanker Tracker')
    expect(fetch).toHaveBeenCalledWith('/api/v1/tankers', expect.anything())
  })

  it('sin foto reciente lo dice', async () => {
    vi.stubGlobal('fetch', answer(200, { ...TANKERS, computed_at: null, vessels: [] }))
    render(<TankersPanel />)
    expect(await screen.findByRole('status')).toHaveTextContent('todavía no tiene una foto')
    expect(screen.queryAllByRole('table')).toHaveLength(0)
  })

  it('sin gateway lo dice y no inventa datos', async () => {
    vi.stubGlobal('fetch', answer(500, null))
    render(<TankersPanel />)
    expect(await screen.findByRole('status')).toHaveTextContent('Sin conexión con el gateway')
  })
})
