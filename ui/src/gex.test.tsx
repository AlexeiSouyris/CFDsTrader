import { render, screen, within } from '@testing-library/react'
import { describe, expect, it } from 'vitest'

import { GexPanel } from '@/components/ui/gex-panel'
import { LiquidityChart } from '@/components/ui/liquidity-chart'
import { gexLines, gexMappedFor, type GatewayGex } from '@/lib/gex'

/** Respuesta inventada con la forma de `gateway_gex.v1` (no son datos de Cboe). */
const GEX: GatewayGex = {
  as_of: '2026-12-01T14:00:00Z',
  max_age_hours: 96,
  assumption: 'Estimación. Supone que los dealers están comprados en calls y vendidos en puts.',
  snapshot: {
    source: 'cboe_delayed',
    underlying: 'SPX',
    retrieved_at: '2026-12-01T13:00:00Z',
    spot: '6000',
    spot_at: '2026-11-30T21:00:00Z',
    contracts_used: 12,
    gamma_source: 'mixed',
    total_gex: '-1500000000',
    regime: 'negative',
    zero_gamma: '6025.5',
    call_wall: '6100',
    put_wall: '5900',
    strikes: [
      { strike: '5900', call_gex: '0', put_gex: '-2000000000', net_gex: '-2000000000' },
      { strike: '6000', call_gex: '100000000', put_gex: '-100000000', net_gex: '0' },
      { strike: '6100', call_gex: '500000000', put_gex: '0', net_gex: '500000000' },
    ],
    top_levels: ['5900', '6100'],
  },
  mapped: [
    {
      target: 'ES',
      instrument_id: 'US500',
      candle_source: 'futures',
      basis: '31.25',
      candle_end: '2026-11-30T21:00:00Z',
      zero_gamma: '6056.75',
      call_wall: '6131.25',
      put_wall: '5931.25',
      top_levels: ['5931.25', '6131.25'],
    },
  ],
}

describe('GEX del SPX (#1086)', () => {
  it('muestra el régimen, las barras por strike y los niveles en SPX y ES', () => {
    const { container } = render(<GexPanel data={GEX} />)
    expect(container.querySelector('[data-gex-regime="negative"]')).toHaveTextContent(
      'régimen negativo',
    )
    expect(container.querySelectorAll('[data-gex-bars] rect')).toHaveLength(3)
    const table = screen.getByRole('table', { name: 'Niveles de GEX' })
    expect(within(table).getByRole('row', { name: /^SPX/ })).toHaveTextContent('6025,5')
    expect(within(table).getByRole('row', { name: /ES \(base 31.25\)/ })).toHaveTextContent(
      '6131,25',
    )
    const text = container.textContent ?? ''
    expect(text).toContain('Estimación, no una señal')
    expect(text).toContain('dealers')
    expect(text).toContain('Vale desde la hora de lectura')
  })

  it('sin foto lo dice y no dibuja nada', () => {
    const { container } = render(<GexPanel data={{ ...GEX, snapshot: null, mapped: [] }} />)
    expect(screen.getByRole('status')).toHaveTextContent('ADR 0026')
    expect(container.querySelector('[data-gex-bars]')).toBeNull()
  })

  it('elige los niveles del gráfico abierto y no repite los ya nombrados', () => {
    expect(gexMappedFor(GEX, 'US500', 'ig')).toBeNull()
    const m = gexMappedFor(GEX, 'US500', 'futures')
    expect(m?.target).toBe('ES')
    const lines = gexLines(m!)
    expect(lines.map((l) => l.kind)).toEqual(['zero_gamma', 'call_wall', 'put_wall'])
    expect(gexMappedFor({ ...GEX, snapshot: null }, 'US500', 'futures')).toBeNull()
  })

  it('dibuja las líneas en el gráfico solo desde la hora de lectura', () => {
    const bars = Array.from({ length: 12 }, (_, i) => {
      const start = new Date(Date.UTC(2026, 11, 1, 11, i * 15)).toISOString()
      const end = new Date(Date.UTC(2026, 11, 1, 11, i * 15 + 15)).toISOString()
      return { start, end, open: '6030', high: '6140', low: '5920', close: '6040' }
    })
    const lines = gexLines(gexMappedFor(GEX, 'US500', 'futures')!).map((l) => ({
      ...l,
      from: GEX.snapshot!.retrieved_at,
    }))
    const { container } = render(
      <LiquidityChart
        instrument="US500"
        bars={bars}
        levels={[]}
        fvgs={[]}
        imbalance={[]}
        refLines={lines}
      />,
    )
    expect(container.querySelectorAll('[data-ref-line]')).toHaveLength(3)
    const later = render(
      <LiquidityChart
        instrument="US500"
        bars={bars}
        levels={[]}
        fvgs={[]}
        imbalance={[]}
        refLines={lines.map((l) => ({ ...l, from: '2026-12-02T00:00:00Z' }))}
      />,
    )
    // leída después de la última vela: todavía no se dibuja nada
    expect(later.container.querySelectorAll('[data-ref-line]')).toHaveLength(0)
  })
})
