import { render, screen, within } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { PredictionMarketsPanel } from '@/components/ui/prediction-markets-panel'
import type { GatewayPredictionMarkets } from '@/lib/prediction-markets'
import { clearRemoteCache } from '@/lib/liquidity-api'

/** Respuesta inventada con la forma de `gateway_prediction_markets.v1` (no son datos reales). */
const PM: GatewayPredictionMarkets = {
  as_of: '2026-12-01T18:00:00Z',
  disclaimer: 'Informativo, no es asesoramiento. No son probabilidades «reales».',
  max_age_hours: 6,
  max_spread: '0.1',
  fed: {
    venue: 'kalshi',
    tag: 'KXFED',
    event_id: 'KXFED-26DEC',
    event_title: 'Fed funds rate after Dec 2026 meeting?',
    close_time: '2026-12-09T18:55:00Z',
    retrieved_at: '2026-12-01T17:40:00Z',
    strikes: [],
    monotone: true,
    buckets: [
      { low: null, high: '4', probability: '0.02' },
      { low: '4', high: '4.25', probability: '0.07' },
      { low: '4.25', high: null, probability: '0.91' },
    ],
  },
  treasury: [
    { tenor: '3M', ref_date: '2026-11-30', yield_pct: '4.3', published_at: '2026-11-30T23:00:00Z' },
  ],
  events: [
    {
      venue: 'polymarket',
      tag: 'geopolitics',
      event_id: 'e-b',
      event_title: 'Evento de prueba',
      retrieved_at: '2026-12-01T17:40:00Z',
      markets: [
        {
          market_id: '2',
          question: '¿Pasa algo?',
          label: null,
          probability: '0.8',
          method: 'last',
          close_time: null,
          volume: '900',
        },
      ],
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

describe('Probabilidades de mercado (#1131)', () => {
  it('muestra el aviso, los rangos de la Fed, la curva y los eventos tal como vienen', async () => {
    vi.stubGlobal('fetch', answer(200, PM))
    render(<PredictionMarketsPanel />)
    const fed = await screen.findByRole('table', { name: /límite superior/ })
    expect(within(fed).getByRole('row', { name: /hasta 4 %/ })).toHaveTextContent('2,0 %')
    expect(within(fed).getByRole('row', { name: /más de 4 % y hasta 4,25 %/ })).toHaveTextContent(
      '7,0 %',
    )
    expect(within(fed).getByRole('row', { name: /más de 4,25 %/ })).toHaveTextContent('91,0 %')
    expect(screen.getByRole('table', { name: /Tesoro/ })).toHaveTextContent('4,3 %')
    expect(screen.getByText('¿Pasa algo?').closest('li')).toHaveTextContent(
      '80,0 % (último precio)',
    )
    expect(screen.getByLabelText('Aviso de los mercados de predicción')).toHaveTextContent(
      'Informativo, no es asesoramiento ni una señal.',
    )
  })

  it('sin fotos dice que no hay datos todavía; sin rangos coherentes, muestra los strikes', async () => {
    vi.stubGlobal('fetch', answer(200, { ...PM, fed: null, events: [] }))
    const { unmount } = render(<PredictionMarketsPanel />)
    expect(await screen.findByText(/Sin datos todavía: no hay fotos guardadas/)).toBeInTheDocument()
    unmount()
    clearRemoteCache()
    const strikes = [
      {
        market_id: 'a',
        floor_strike: '4',
        yes_bid: '0.4',
        yes_ask: '0.42',
        last_price: null,
        probability_above: '0.41',
        method: 'mid' as const,
      },
    ]
    vi.stubGlobal(
      'fetch',
      answer(200, { ...PM, fed: { ...PM.fed!, monotone: false, buckets: [], strikes } }),
    )
    render(<PredictionMarketsPanel />)
    expect(await screen.findByText(/no se arman rangos/)).toBeInTheDocument()
    expect(screen.getByText(/Más de 4 %: 41,0 %/)).toBeInTheDocument()
  })

  it('sin gateway lo dice', async () => {
    vi.stubGlobal('fetch', answer(503, null))
    render(<PredictionMarketsPanel />)
    expect(await screen.findByText(/Sin conexión con el gateway/)).toBeInTheDocument()
  })
})
