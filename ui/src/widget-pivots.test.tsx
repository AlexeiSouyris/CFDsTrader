/**
 * Lección 4.1 (#925): los pivotes del motor aparecen recién en su vela de confirmación.
 */
import { fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import instruments from '../e2e/fixtures/instruments.json'
import view from '@/mocks/liquidity-us100-15m.json'
import { PivotsWidget } from '@/components/academy-widgets/pivots'

const layers = view.analysis.layers
const from = view.candles.length - 120

function gateway(body: unknown = view) {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: string | URL | Request) => {
      const url = new URL(String(input), 'http://ui.test')
      if (url.pathname === '/api/v1/instruments') return Response.json(instruments)
      if (url.pathname === '/api/v1/liquidity') {
        expect(url.searchParams.get('timeframe')).toBe('15m')
        return Response.json(body)
      }
      return new Response('sin ruta', { status: 404 })
    }),
  )
}

beforeEach(() => gateway())
afterEach(() => vi.unstubAllGlobals())

/** Cuántos pivotes de la ventana ya estaban confirmados en la vela `at` (índice de la vista). */
const confirmedAt = (at: number) =>
  layers.pivots.filter((p) => p.index >= from && p.confirmed_index <= at).length

describe('pivote confirmado (lección 4.1, #925)', () => {
  it('avanza vela por vela y cada pivote aparece en su vela de confirmación', async () => {
    render(<PivotsWidget />)
    await screen.findByText(/3 velas de confirmación/)
    expect(screen.getByText(/Pivotes confirmados a la vista: \d+/)).toHaveTextContent(
      `Pivotes confirmados a la vista: ${confirmedAt(from + 30)}.`,
    )
    // avanzar hasta la vela que confirma el próximo pivote
    const next = layers.pivots.find((p) => p.index >= from && p.confirmed_index > from + 30)!
    for (let at = from + 30; at < next.confirmed_index; at++)
      fireEvent.click(screen.getByRole('button', { name: /Siguiente vela/ }))
    expect(screen.getByText(/Esta vela confirmó un/)).toHaveTextContent(
      next.kind === 'high' ? 'confirmó un alto' : 'confirmó un bajo',
    )
    expect(screen.getByText(/Pivotes confirmados a la vista/)).toHaveTextContent(
      `Pivotes confirmados a la vista: ${confirmedAt(next.confirmed_index)}.`,
    )
    fireEvent.click(screen.getByRole('button', { name: /Volver al inicio/ }))
    expect(screen.getByText(/ningún pivote nuevo|confirmó/)).toBeInTheDocument()
  })

  it('sin la capa del motor lo dice; sin motor no muestra nada inventado', async () => {
    gateway({ ...view, analysis: { ...view.analysis, layers: undefined } })
    const { unmount } = render(<PivotsWidget />)
    expect(await screen.findByRole('note')).toHaveTextContent('no mandó la capa de pivotes')
    unmount()
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('caído', { status: 502 })),
    )
    render(<PivotsWidget />)
    expect(await screen.findByRole('alert')).toHaveTextContent('No se pudo leer la vista del motor')
  })
})
