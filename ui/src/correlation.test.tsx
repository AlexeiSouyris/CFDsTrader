import { fireEvent, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { CorrelationPanel } from '@/components/ui/correlation-panel'
import type { GatewayCorrelation } from '@/lib/analytics-contracts'

/** Respuesta inventada con la forma de `gateway_correlation.v1` (no son datos reales). */
const BODY: GatewayCorrelation = {
  as_of: '2026-12-01T12:00:00Z',
  label: 'descriptivo, no es una señal',
  windows: [20, 60, 250],
  break_threshold: '0.5',
  break_lookback: 60,
  series: [
    { id: 'US500', label: 'S&P 500 (futuro)', last_date: '2026-11-27' },
    { id: 'XAU', label: 'Oro (futuro)', last_date: '2026-11-27' },
    { id: 'CL', label: 'Crudo WTI (futuro)', last_date: null },
  ],
  pairs: [
    {
      a: 'US500',
      b: 'XAU',
      date: '2026-11-27',
      values: ['-0.42', '0.05', '0.12'],
      in_break: true,
      breaks: ['2026-11-10'],
    },
    { a: 'US500', b: 'CL', date: null, values: [null, null, null], in_break: false, breaks: [] },
    { a: 'XAU', b: 'CL', date: null, values: [null, null, null], in_break: false, breaks: [] },
  ],
}

afterEach(() => vi.unstubAllGlobals())

describe('Correlación móvil (#1039)', () => {
  it('muestra la matriz de la ventana elegida, marca series sin datos y los quiebres', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(JSON.stringify(BODY), { status: 200 })),
    )
    render(<CorrelationPanel />)
    expect(await screen.findByText('descriptivo, no es una señal')).toBeInTheDocument()
    expect(screen.getByText('(sin datos)')).toBeInTheDocument()
    expect(screen.getAllByText('−0,42')).toHaveLength(2)
    expect(screen.getAllByLabelText('quiebre de régimen')).toHaveLength(2)
    expect(screen.getByText(/sigue en quiebre/)).toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: '250 días' }))
    expect(screen.getAllByText('+0,12')).toHaveLength(2)
  })
})
