/**
 * Lección 4.3 (#925): el fondo de cada vela es la tendencia de 1 h del motor y los dobles se
 * marcan en su gatillo.
 */
import { fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import instruments from '../e2e/fixtures/instruments.json'
import view from '@/mocks/liquidity-us100-15m.json'
import { TrendWidget } from '@/components/academy-widgets/trend'

const layers = view.analysis.layers

function gateway(body: unknown = view) {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: string | URL | Request) => {
      const url = new URL(String(input), 'http://ui.test')
      if (url.pathname === '/api/v1/instruments') return Response.json(instruments)
      if (url.pathname === '/api/v1/liquidity')
        return url.searchParams.get('instrument') === 'US100'
          ? Response.json(body)
          : Response.json({ ...view, candles: [], analysis: undefined })
      return new Response('sin ruta', { status: 404 })
    }),
  )
}

beforeEach(() => gateway())
afterEach(() => vi.unstubAllGlobals())

describe('tendencia de 1 h y dobles (lección 4.3, #925)', () => {
  it('pinta cada vela con la tendencia del motor y marca los dobles a la vista', async () => {
    const { container } = render(<TrendWidget />)
    await screen.findByText(/velas de 15 m\. El fondo/)
    const n = view.candles.length
    const from = n - 120
    const tones = layers.trend_1h.slice(from)
    for (const tone of ['up', 'down', 'neutral'] as const)
      expect(container.querySelectorAll(`[data-band="${tone}"]`)).toHaveLength(
        tones.filter((t) => t === tone).length,
      )
    const last = layers.trend_1h[n - 1]
    expect(screen.getByText(/Tendencia de 1 h en la última vela/).nextSibling).toHaveTextContent(
      last === 'up' ? 'alcista' : last === 'down' ? 'bajista' : 'neutral',
    )
    const seen = layers.doubles.filter((d) => d.first_index >= from).length
    expect(screen.getByText(/Dobles techos y suelos a la vista/).nextSibling).toHaveTextContent(
      String(seen),
    )
    const picked = screen.getByText(/extremos 1 y 2, gatillo y neckline/)
    expect(picked).toHaveTextContent(`(${seen} de ${seen})`)
    fireEvent.click(screen.getByRole('button', { name: 'Otro doble' }))
    expect(picked).toHaveTextContent(`(1 de ${seen})`)
    // hacia atrás aparecen más velas y menos tendencia (calentamiento)
    fireEvent.click(screen.getByRole('button', { name: /Antes/ }))
    expect(screen.getByRole('button', { name: /Después/ })).toBeEnabled()
  })

  it('sin la capa de tendencia lo dice; sin motor no inventa nada', async () => {
    gateway({ ...view, analysis: { ...view.analysis, layers: { ...layers, trend_1h: undefined } } })
    const { unmount } = render(<TrendWidget />)
    expect(await screen.findByRole('note')).toHaveTextContent('no mandó la capa de tendencia')
    unmount()
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('caído', { status: 502 })),
    )
    render(<TrendWidget />)
    expect(await screen.findByRole('alert')).toHaveTextContent('No se pudo leer la vista del motor')
  })
})
