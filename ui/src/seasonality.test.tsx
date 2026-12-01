import { render, screen, within } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { SeasonalityPanel } from '@/components/ui/seasonality-panel'
import type { GatewaySeasonality } from '@/lib/analytics-contracts'

/** Respuesta inventada con la forma de `gateway_seasonality.v1` (no son datos reales). */
const BODY: GatewaySeasonality = {
  as_of: '2026-12-01T12:00:00Z',
  label: 'descriptivo, no es un pronóstico',
  eia: {
    source: 'U.S. Energy Information Administration',
    band_years: 5,
    series: [
      {
        series_id: 'PET.WCESTUS1.W',
        title: 'Weekly U.S. Ending Stocks excluding SPR of Crude Oil',
        unit: 'thousand_barrels',
        year: 2026,
        band_from: 2021,
        band_to: 2025,
        weeks: [
          {
            week: 1,
            period_end: '2026-01-02',
            value: '420000',
            min: '410000',
            max: '450000',
            avg: '430000',
            years: 5,
          },
          {
            week: 2,
            period_end: null,
            value: null,
            min: '411000',
            max: '451000',
            avg: '431000.5',
            years: 5,
          },
        ],
      },
      {
        series_id: 'PET.WCSSTUS1.W',
        title: 'Weekly U.S. Ending Stocks of Crude Oil in SPR',
        unit: 'thousand_barrels',
        year: null,
        band_from: null,
        band_to: null,
        weeks: [],
      },
    ],
  },
  monthly: {
    years: 10,
    instruments: [
      {
        instrument_id: 'US500.FUT',
        rows: [
          {
            year: 2026,
            months: ['5', '-2.5', null, null, null, null, null, null, null, null, null, null],
          },
        ],
        stats: Array.from({ length: 12 }, (_, i) => ({
          month: i + 1,
          n: i < 2 ? 1 : 0,
          mean: i === 0 ? '5' : i === 1 ? '-2.5' : null,
          positive: i === 0 ? 1 : 0,
        })),
      },
    ],
  },
}

afterEach(() => vi.unstubAllGlobals())

describe('Estacionalidad (#1037)', () => {
  it('muestra el rótulo, la banda de la EIA y el mapa mensual tal cual los manda el motor', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(JSON.stringify(BODY), { status: 200 })),
    )
    render(<SeasonalityPanel />)
    expect(await screen.findByText('descriptivo, no es un pronóstico')).toBeInTheDocument()
    expect(screen.getByRole('img', { name: /2026 contra la banda 2021–2025/ })).toBeInTheDocument()
    // La serie sin datos no se ofrece.
    expect(screen.getAllByRole('option').map((o) => o.textContent)).not.toContain(
      'Weekly U.S. Ending Stocks of Crude Oil in SPR',
    )
    const row = screen.getByRole('row', { name: /^2026/ })
    expect(within(row).getByText('+5,0')).toBeInTheDocument()
    expect(within(row).getByText('−2,5')).toBeInTheDocument()
    expect(screen.getByRole('row', { name: /Subió/ })).toHaveTextContent('1/1')
  })

  it('sin gateway lo dice y no inventa datos', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('error', { status: 503 })),
    )
    render(<SeasonalityPanel />)
    expect(await screen.findByText(/Sin conexión con el gateway/)).toBeInTheDocument()
  })
})
