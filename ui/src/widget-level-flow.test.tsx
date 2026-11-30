/**
 * Lección 11.7 (#967): el ejercicio de replay salta al toque que marca el motor, pide las tres
 * respuestas y recién después muestra la del motor; no calcula nada.
 */
import { act, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { LevelFlowExercise } from '@/components/academy-widgets/level-flow'
import type { FlowBar, SessionFlowDay } from '@/lib/widget-session-flow-api'

const none: FlowBar = {
  est_delta: '0',
  cum_delta: '0',
  touched: [],
  exhaustion: null,
  divergence: null,
}

function day(): SessionFlowDay {
  const starts = [
    '2014-01-07T14:15:00Z',
    '2014-01-07T14:30:00Z',
    '2014-01-07T14:45:00Z',
    '2014-01-07T15:00:00Z',
    '2014-01-07T15:15:00Z',
  ]
  return {
    instrument_id: 'US500',
    instruments: ['US500'],
    seed: '7',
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
      high: '1801',
      low: '1795',
      close: '1797',
      volume: '1000',
    })),
    atr: starts.map(() => '4'),
    levels: [
      {
        kind: 'pd_low',
        price: '1796',
        window_start: '2014-01-06T14:30:00Z',
        exists_from: '2014-01-06T21:00:00Z',
      },
      {
        kind: 'pd_high',
        price: '1810',
        window_start: '2014-01-06T14:30:00Z',
        exists_from: '2014-01-06T21:00:00Z',
      },
    ],
    flow: [
      none,
      { ...none, est_delta: '-800' },
      { ...none, est_delta: '-500' },
      {
        ...none,
        est_delta: '-200',
        touched: ['pd_low'],
        exhaustion: 'sellers',
      },
      none,
    ],
  }
}

beforeEach(() => {
  vi.useFakeTimers()
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: string | URL | Request, init?: RequestInit) => {
      const path = new URL(String(input), 'http://ui.test').pathname
      if (path !== '/api/v1/academy/widgets/session_flow' || init?.method !== 'POST')
        return new Response('sin ruta', { status: 404 })
      return Response.json(day())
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

describe('LevelFlowExercise', () => {
  it('va al toque, pide las tres respuestas y muestra la del motor', async () => {
    render(<LevelFlowExercise />)
    await settle()
    expect(screen.queryByTestId('level-flow-questions')).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: 'Próximo toque' }))
    expect(screen.getByTestId('level-flow-questions')).toBeInTheDocument()
    const reveal = screen.getByRole('button', { name: 'Ver la respuesta del motor' })
    expect(reveal).toBeDisabled()
    fireEvent.click(screen.getByRole('button', { name: /Día anterior bajo/ }))
    fireEvent.click(screen.getByRole('button', { name: 'Agotamiento de vendedores' }))
    fireEvent.click(screen.getByRole('button', { name: 'Ninguna divergencia' }))
    fireEvent.click(reveal)
    const answer = screen.getByTestId('level-flow-answer')
    expect(answer).toHaveTextContent('Día anterior bajo')
    expect(answer).toHaveTextContent('Agotamiento de vendedores')
    expect(answer).toHaveTextContent('−800 · −500 · −200')
    expect(screen.getByText(/Aciertos: 3 de 3/)).toBeInTheDocument()
    // después del último toque no hay más
    expect(screen.getByRole('button', { name: 'Próximo toque' })).toBeDisabled()
  })

  it('una respuesta equivocada no suma', async () => {
    render(<LevelFlowExercise />)
    await settle()
    fireEvent.click(screen.getByRole('button', { name: 'Próximo toque' }))
    fireEvent.click(screen.getByRole('button', { name: /Día anterior alto/ }))
    fireEvent.click(screen.getByRole('button', { name: 'Ningún agotamiento' }))
    fireEvent.click(screen.getByRole('button', { name: 'Ninguna divergencia' }))
    fireEvent.click(screen.getByRole('button', { name: 'Ver la respuesta del motor' }))
    expect(screen.getByText(/Aciertos: 1 de 3/)).toBeInTheDocument()
  })
})
