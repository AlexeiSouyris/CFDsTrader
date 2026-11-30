/**
 * Lección 11.5 (#967): el día y los niveles vienen del motor; un nivel aparece recién cuando el
 * replay llega a su `exists_from` y «Otro día» pide otro sorteo.
 */
import { act, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { SessionLevelsReplay } from '@/components/academy-widgets/session-levels'
import type { SessionFlowDay } from '@/lib/widget-session-flow-api'

const posts: Record<string, unknown>[] = []

/** Tres velas de la noche y seis de la sesión (abre 14:30 UTC). */
function day(seed: string): SessionFlowDay {
  const starts = [
    '2014-01-07T13:45:00Z',
    '2014-01-07T14:00:00Z',
    '2014-01-07T14:15:00Z',
    '2014-01-07T14:30:00Z',
    '2014-01-07T14:45:00Z',
    '2014-01-07T15:00:00Z',
    '2014-01-07T15:15:00Z',
    '2014-01-07T15:30:00Z',
    '2014-01-07T15:45:00Z',
  ]
  const flat = { est_delta: '0', cum_delta: null, touched: [], exhaustion: null, divergence: null }
  return {
    instrument_id: 'US500',
    instruments: ['US500', 'US100', 'US30'],
    seed,
    timeframe: '15m',
    day: '2014-01-07',
    open: '2014-01-07T14:30:00Z',
    close: '2014-01-07T21:00:00Z',
    prior_day: '2014-01-06',
    params: {
      opening_range_minutes: 30,
      initial_balance_minutes: 60,
      value_area: '0.7',
      touch_tolerance_atr: '0.1',
      exhaustion_bars: 3,
      pivot_strength: 3,
      atr_period: 14,
    },
    candles: starts.map((start) => ({
      start,
      open: '1800',
      high: '1805',
      low: '1795',
      close: '1801',
      volume: '1000',
    })),
    atr: starts.map(() => '5'),
    levels: [
      {
        kind: 'pd_high',
        price: '1810',
        window_start: '2014-01-06T14:30:00Z',
        exists_from: '2014-01-06T21:00:00Z',
      },
      {
        kind: 'on_low',
        price: '1790',
        window_start: '2014-01-06T21:00:00Z',
        exists_from: '2014-01-07T14:30:00Z',
      },
      {
        kind: 'or_high',
        price: '1806',
        window_start: '2014-01-07T14:30:00Z',
        exists_from: '2014-01-07T15:00:00Z',
      },
    ],
    flow: starts.map(() => flat),
  }
}

let n = 0

beforeEach(() => {
  vi.useFakeTimers()
  posts.length = 0
  n = 0
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: string | URL | Request, init?: RequestInit) => {
      const path = new URL(String(input), 'http://ui.test').pathname
      if (path !== '/api/v1/academy/widgets/session_flow' || init?.method !== 'POST')
        return new Response('sin ruta', { status: 404 })
      posts.push(JSON.parse(String(init.body)) as Record<string, unknown>)
      n += 1
      return Response.json(day(String(100 + n)))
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

describe('SessionLevelsReplay', () => {
  it('arranca en la apertura y muestra solo los niveles que ya existen', async () => {
    const { container } = render(<SessionLevelsReplay />)
    await settle()
    expect(posts).toHaveLength(1)
    // en la vela de la apertura (cierra 14:45): día anterior y overnight, sin ORB
    const shown = () =>
      [...container.querySelectorAll('[data-level]')].map((e) => e.getAttribute('data-level'))
    expect(shown()).toEqual(['pd_high', 'on_low'])
    expect(screen.getByText(/2 niveles existen/)).toBeInTheDocument()
    // la vela de las 14:45 cierra a las 15:00: ahí existe el ORB
    fireEvent.click(screen.getByRole('button', { name: 'Vela siguiente' }))
    expect(shown()).toEqual(['pd_high', 'on_low', 'or_high'])
    expect(container.querySelector('[data-chart-level="or_high"]')).not.toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Volver a la apertura' }))
    expect(shown()).toEqual(['pd_high', 'on_low'])
  })

  it('«Otro día» pide otro sorteo al motor', async () => {
    render(<SessionLevelsReplay />)
    await settle()
    fireEvent.click(screen.getByRole('button', { name: /Otro día/ }))
    await settle()
    expect(posts).toHaveLength(2)
    expect(posts.every((p) => p.seed === null)).toBe(true)
  })

  it('sin el motor no muestra niveles inventados', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('caído', { status: 503 })),
    )
    const { container } = render(<SessionLevelsReplay />)
    await settle()
    expect(screen.getByRole('alert')).toBeInTheDocument()
    expect(container.querySelectorAll('[data-level]')).toHaveLength(0)
  })
})
