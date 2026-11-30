/**
 * Lección 2.3 (#925): la orden se decide al cierre de una vela y se ejecuta en la apertura de la
 * siguiente; los números son los del motor.
 */
import { fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { NewsFillWidget } from '@/components/academy-widgets/news-fill'
import type { NewsFill } from '@/lib/widget-news-api'

const bar = (k: number) => ({
  start: `2017-03-15T${String(10 + Math.floor(k / 4)).padStart(2, '0')}:${String((k % 4) * 15).padStart(2, '0')}:00Z`,
  open: String(2350 + k),
  high: String(2352 + k),
  low: String(2349 + k),
  close: String(2351 + k),
})

/** respuesta fija del «motor» de prueba; las cuentas de verdad están en los tests de Rust */
const DAY: NewsFill = {
  instrument_id: 'US500',
  instruments: ['US500', 'US100', 'US30'],
  seed: '7',
  timeframe: '15m',
  release: { series: 'cpi', published_at: '2017-03-15T12:30:00Z' },
  release_index: 10,
  bars: Array.from({ length: 21 }, (_, k) => bar(k)),
  executions: Array.from({ length: 21 }, (_, k) =>
    k === 20
      ? null
      : {
          decision_close: String(2351 + k),
          next_open: String(2351 + k + 6),
          moved_points: '6',
          fill_long: `${2357 + k}.64`,
          fill_short: `${2356 + k}.36`,
        },
  ),
  spread_points: '0.9',
  adverse_points: '0.64',
}

const posts: unknown[] = []
beforeEach(() => {
  posts.length = 0
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: string | URL | Request, init?: RequestInit) => {
      const path = new URL(String(input), 'http://ui.test').pathname
      if (path !== '/api/v1/academy/widgets/news_fill') return new Response('', { status: 404 })
      posts.push(JSON.parse(String(init?.body)))
      return Response.json(DAY)
    }),
  )
})
afterEach(() => vi.unstubAllGlobals())

describe('slippage en un día de noticia (lección 2.3, #925)', () => {
  it('la orden al cierre de t se ejecuta en la apertura de t+1 con lo que manda el motor', async () => {
    render(<NewsFillWidget />)
    expect(await screen.findByText('CPI (inflación de EE. UU.)')).toBeInTheDocument()
    expect(screen.getByText('La noticia todavía no salió.')).toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: /Siguiente vela/ }))
    fireEvent.click(screen.getByRole('button', { name: /Siguiente vela/ }))
    // cursor en la vela 10 (la de la noticia, 12:30): comprar al cierre
    fireEvent.click(screen.getByRole('button', { name: 'Comprar al cierre' }))
    const box = screen.getByText(/Decidiste al cierre de las 12:30 UTC/).closest('dl')!
    expect(box).toHaveTextContent('2.361')
    expect(box).toHaveTextContent('Se ejecutó en la apertura de las 12:45 UTC2.367')
    expect(box).toHaveTextContent('+6 puntos')
    expect(box).toHaveTextContent('0,64 puntos en contra')
    expect(box).toHaveTextContent('2.367,64')
    // una sola orden por día
    expect(screen.getByRole('button', { name: 'Vender al cierre' })).toBeDisabled()
  })

  it('otro día u otro instrumento piden al motor; sin motor no inventa nada', async () => {
    render(<NewsFillWidget />)
    await screen.findByText('CPI (inflación de EE. UU.)')
    fireEvent.click(screen.getByRole('button', { name: 'US100' }))
    fireEvent.click(screen.getByRole('button', { name: 'Otro día' }))
    await vi.waitFor(() => expect(posts.length).toBeGreaterThanOrEqual(3))
    expect(posts).toContainEqual({ instrument_id: 'US100', seed: null })

    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('caído', { status: 503 })),
    )
    fireEvent.click(screen.getByRole('button', { name: 'Otro día' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('No se pudo pedir el día al motor')
  })
})
