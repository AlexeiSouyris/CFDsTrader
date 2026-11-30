/**
 * Lección 2.1 (#925): la vela y los números del spread vienen del motor; cambiar el stop mantiene
 * la vela (misma semilla) y «Otra vela» pide una nueva.
 */
import { act, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { SpreadWidget } from '@/components/academy-widgets/spread'

const posts: Record<string, unknown>[] = []
let n = 0

function answer(req: Record<string, unknown>) {
  n += 1
  return {
    instrument_id: (req.instrument_id as string | null) ?? 'US500',
    instruments: ['US500', 'US100', 'US30'],
    seed: (req.seed as string | null) ?? String(1000 + n),
    timeframe: '15m',
    candle: {
      start: '2019-03-12T15:30:00Z',
      open: '2800.25',
      high: '2803.5',
      low: '2799',
      close: '2802',
    },
    spread_points: '0.9',
    range_points: '4.5',
    spread_pct_of_range: '20',
    stop_points: req.stop_points ?? null,
    spread_r: req.stop_points ? '0.23' : null,
  }
}

beforeEach(() => {
  vi.useFakeTimers()
  posts.length = 0
  n = 0
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: string | URL | Request, init?: RequestInit) => {
      const path = new URL(String(input), 'http://ui.test').pathname
      if (path !== '/api/v1/academy/widgets/candle_spread' || init?.method !== 'POST')
        return new Response('sin ruta', { status: 404 })
      const req = JSON.parse(String(init.body)) as Record<string, unknown>
      posts.push(req)
      return Response.json(answer(req))
    }),
  )
})
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

const settle = async () => {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(400)
  })
}

describe('spread sobre una vela (lección 2.1, #925)', () => {
  it('muestra lo que manda el motor y dibuja la franja del spread', async () => {
    const { container } = render(<SpreadWidget />)
    await settle()
    expect(posts[0]).toEqual({ instrument_id: null, seed: null, stop_points: '4' })
    expect(screen.getByText('4,5 puntos')).toBeInTheDocument()
    expect(screen.getByText('20 %')).toBeInTheDocument()
    expect(screen.getByText('0,23 R con un stop de 4 puntos')).toBeInTheDocument()
    expect(container.querySelector('[data-spread-band]')).not.toBeNull()
    expect(screen.getByRole('img')).toHaveAccessibleName(/franja del spread de 0,9 puntos/)
  })

  it('cambiar el stop mantiene la vela; otra vela o instrumento piden una nueva', async () => {
    render(<SpreadWidget />)
    await settle()
    const first = posts.length
    fireEvent.change(screen.getByRole('textbox', { name: /Stop/ }), { target: { value: '8' } })
    await settle()
    expect(posts.slice(first).at(-1)).toEqual({
      instrument_id: null,
      seed: '1001',
      stop_points: '8',
    })

    fireEvent.click(screen.getByRole('button', { name: 'Otra vela' }))
    await settle()
    expect(posts.at(-1)).toMatchObject({ seed: null })

    fireEvent.click(screen.getByRole('button', { name: 'US100' }))
    await settle()
    expect(posts.at(-1)).toEqual({ instrument_id: 'US100', seed: null, stop_points: '8' })
  })

  it('sin stop pide poner uno; sin motor no inventa nada', async () => {
    render(<SpreadWidget />)
    fireEvent.change(screen.getByRole('textbox', { name: /Stop/ }), { target: { value: '' } })
    await settle()
    expect(posts.at(-1)).toMatchObject({ stop_points: null })
    expect(screen.getByText('poné un stop')).toBeInTheDocument()

    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('caído', { status: 503 })),
    )
    fireEvent.click(screen.getByRole('button', { name: 'Otra vela' }))
    await settle()
    expect(screen.getByRole('alert')).toHaveTextContent('No se pudo pedir la vela al motor')
  })
})
