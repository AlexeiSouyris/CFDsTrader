/**
 * Botón "Script para TradingView" (#944, `pine_export.v1`): pide el script al gateway con la
 * misma vista y muestra lo que manda el motor. El script de prueba es falso.
 */
import { fireEvent, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { PineExportButton } from '@/components/ui/pine-export-button'
import { pineUrl, type PineExport } from '@/lib/pine-api'

const PINE: PineExport = {
  instrument_id: 'US100',
  timeframe: '15m',
  source: 'ig',
  generated_at: '2026-11-30T12:00:00Z',
  as_of: '2026-11-30T11:45:00Z',
  pine_version: 6,
  filename: 'cfdstrader_US100_15m_20261130T120000Z.pine',
  counts: { liquidity_levels: 2, support_resistance: 1, pivots: 7, signals: 3 },
  truncated: false,
  script: '//@version=6\n// prueba\n',
}

afterEach(() => vi.unstubAllGlobals())

describe('PineExportButton', () => {
  it('pide la misma vista y muestra la foto con su fecha', async () => {
    const fetchMock = vi.fn(() =>
      Promise.resolve(new Response(JSON.stringify(PINE), { status: 200 })),
    )
    vi.stubGlobal('fetch', fetchMock)
    render(<PineExportButton instrument="US100" timeframe="15m" source="ibkr" />)
    fireEvent.click(screen.getByRole('button', { name: 'Script para TradingView' }))
    expect(fetchMock).toHaveBeenCalledWith(
      '/api/v1/pine?instrument=US100&timeframe=15m&source=ibkr',
      expect.anything(),
    )
    const status = await screen.findByRole('status')
    expect(status.textContent).toContain('2 niveles')
    expect(status.textContent).toContain('7 pivotes y 3 señales')
    expect(status.textContent).toContain('solo informativo')
    expect(screen.getByRole('button', { name: 'Descargar .pine' })).toBeTruthy()
    expect(screen.getByRole('button', { name: 'Copiar' })).toBeTruthy()
  })

  it('avisa si el gateway falla', async () => {
    vi.stubGlobal('fetch', () => Promise.resolve(new Response('x', { status: 500 })))
    render(<PineExportButton instrument="US100" timeframe="1d" source="ig" />)
    fireEvent.click(screen.getByRole('button', { name: 'Script para TradingView' }))
    expect((await screen.findByRole('alert')).textContent).toContain('500')
  })

  it('sin source para IG', () => {
    expect(pineUrl('DE40', '1h', 'ig')).toBe('/api/v1/pine?instrument=DE40&timeframe=1h')
  })
})
