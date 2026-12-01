import { render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { DegreeDaysPanel } from '@/components/ui/degree-days-panel'
import type { GatewayDegreeDays } from '@/lib/degree-days'
import type { GatewayEnergy } from '@/lib/energy-contracts'
import { clearRemoteCache } from '@/lib/liquidity-api'

/** Respuestas inventadas con la forma de los contratos (no son datos reales). */
const DD: GatewayDegreeDays = {
  as_of: '2026-12-01T12:00:00Z',
  region: 'CONUS',
  normals_period: '1981-2010',
  source: 'NOAA Climate Prediction Center (datos diarios preliminares)',
  note: 'La diferencia contra la normal es cálculo nuestro. Contexto, no una señal.',
  last_available_at: '2026-12-01T09:05:00Z',
  weeks: [
    {
      week_end: '2026-11-27',
      days_hdd: 7,
      days_cdd: 7,
      complete: true,
      hdd: '210',
      hdd_normal: '175',
      hdd_vs_normal: '35',
      cdd: '0',
      cdd_normal: '7',
      cdd_vs_normal: '-7',
    },
    {
      week_end: '2026-12-04',
      days_hdd: 2,
      days_cdd: 2,
      complete: false,
      hdd: '40',
      hdd_normal: '52',
      hdd_vs_normal: '-12',
      cdd: '0',
      cdd_normal: '0',
      cdd_vs_normal: '0',
    },
  ],
  days: [],
}

const ENERGY: GatewayEnergy = {
  as_of: '2026-12-01T12:00:00Z',
  source: 'U.S. Energy Information Administration',
  series: [
    {
      series_id: 'PET.WDISTUS1.W',
      title: 'Weekly U.S. Ending Stocks of Distillate Fuel Oil',
      report: 'wpsr',
      unit: 'thousand_barrels',
      points: [
        {
          period_end: '2026-11-27',
          value: '112345',
          vintage: 'first',
          released_at: '2026-12-02T15:30:00Z',
          retrieved_at: '2026-12-02T15:32:00Z',
          change: '-1500',
        },
      ],
    },
  ],
}

function gateway(dd: unknown, ok = true) {
  return vi.fn(async (url: string) => {
    if (!ok) return new Response('error', { status: 503 })
    const body = url.includes('degree-days') ? dd : ENERGY
    return new Response(JSON.stringify(body), { status: 200 })
  }) as unknown as typeof fetch
}

afterEach(() => vi.unstubAllGlobals())

describe('Grados-día vs normal + destilados (#1131)', () => {
  it('pone cada semana con su diferencia contra la normal y el inventario de esa semana', async () => {
    vi.stubGlobal('fetch', gateway(DD))
    render(<DegreeDaysPanel />)
    const full = await screen.findByRole('row', { name: /27/ })
    expect(full).toHaveTextContent('210')
    expect(full).toHaveTextContent('+35')
    expect(full).toHaveTextContent('−7')
    expect(await screen.findByText('112.345')).toBeInTheDocument()
    expect(full).toHaveTextContent('−1.500')
    const partial = document.querySelector('[data-week="2026-12-04"]')
    expect(partial).toHaveTextContent('incompleta (2/7 días)')
    expect(partial).toHaveTextContent('−12')
    expect(screen.getByText(/normal 1981-2010/)).toBeInTheDocument()
    expect(screen.getByText(/Contexto, no una señal/)).toBeInTheDocument()
  })

  it('sin datos dice que la fuente está apagada; sin gateway, lo dice', async () => {
    vi.stubGlobal('fetch', gateway({ ...DD, last_available_at: null, normals_period: null }))
    const { unmount } = render(<DegreeDaysPanel />)
    expect(await screen.findByText(/apagada hasta que se apruebe el ADR 0027/)).toBeInTheDocument()
    unmount()
    clearRemoteCache()
    vi.stubGlobal('fetch', gateway(DD, false))
    render(<DegreeDaysPanel />)
    expect(await screen.findByText(/Sin conexión con el gateway/)).toBeInTheDocument()
  })
})
