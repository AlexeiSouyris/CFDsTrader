/**
 * Alertas de TradingView (#944, `tradingview_alert.v1`): la lista que muestran la Terminal y el
 * Diario. Las alertas son **de prueba** y las manda un gateway falso.
 */
import { render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { TradingViewAlerts } from '@/components/ui/tradingview-alerts'
import { clearRemoteCache } from '@/lib/liquidity-api'
import type { TradingViewAlert } from '@/lib/tradingview-api'

const ALERTS: TradingViewAlert[] = [
  {
    seq: 2,
    received_at: '2026-11-30T12:00:00Z',
    ticker: 'US100',
    exchange: 'CAPITALCOM',
    interval: '15',
    price: '21000.25',
    alert_time: '2026-11-30T11:59:00Z',
    message: 'US100 cruzó 21000 (prueba)',
  },
  {
    seq: 1,
    received_at: '2026-11-30T11:00:00Z',
    ticker: null,
    exchange: null,
    interval: null,
    price: null,
    alert_time: null,
    message: 'sin datos de mercado (prueba)',
  },
]

function gateway(reply: () => Response) {
  vi.stubGlobal(
    'fetch',
    vi.fn((url: string) =>
      Promise.resolve(
        url === '/api/v1/tradingview/alerts' ? reply() : new Response('', { status: 404 }),
      ),
    ),
  )
}

afterEach(() => {
  vi.unstubAllGlobals()
  clearRemoteCache()
})

describe('TradingViewAlerts', () => {
  it('muestra lo que guardó el motor, la más nueva primero, y dice que es solo informativo', async () => {
    gateway(() => new Response(JSON.stringify(ALERTS), { status: 200 }))
    render(<TradingViewAlerts />)
    const items = await screen.findAllByRole('listitem')
    expect(items).toHaveLength(2)
    expect(items[0].textContent).toContain('CAPITALCOM:US100 · 15')
    expect(items[0].textContent).toContain('21000.25')
    expect(items[0].textContent).toContain('US100 cruzó 21000 (prueba)')
    expect(items[1].textContent).toContain('sin datos de mercado (prueba)')
    expect(screen.getByText(/no las usa para decidir ni para\s+enviar órdenes/)).toBeTruthy()
  })

  it('sin alertas lo dice', async () => {
    gateway(() => new Response('[]', { status: 200 }))
    render(<TradingViewAlerts />)
    expect(await screen.findByText('Todavía no llegó ninguna alerta de TradingView.')).toBeTruthy()
  })

  it('sin gateway no inventa nada', async () => {
    gateway(() => new Response('x', { status: 500 }))
    render(<TradingViewAlerts />)
    expect(await screen.findByText(/Sin conexión con el gateway/)).toBeTruthy()
  })
})
