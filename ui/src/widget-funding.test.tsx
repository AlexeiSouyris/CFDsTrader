/**
 * Lección 2.2 (#925): la financiación de N noches la calcula el motor con el tipo del día elegido.
 */
import { act, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import instruments from '../e2e/fixtures/instruments.json'
import { FundingWidget } from '@/components/academy-widgets/funding'

const asked: URLSearchParams[] = []

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date'] })
  vi.setSystemTime(new Date('2026-11-30T12:00:00Z'))
  asked.length = 0
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: string | URL | Request) => {
      const url = new URL(String(input), 'http://ui.test')
      if (url.pathname === '/api/v1/instruments') return Response.json(instruments)
      if (url.pathname !== '/api/v1/paper/costs') return new Response('', { status: 404 })
      const q = url.searchParams
      asked.push(q)
      // respuesta fija del «motor» de prueba: el test mira que se muestre tal cual
      return Response.json({
        instrument_id: q.get('instrument_id'),
        side: q.get('side'),
        size: q.get('size'),
        reference: q.get('price'),
        price_given: true,
        nights: Number(q.get('nights')),
        benchmark_pct: '3.94',
        admin_fee_pct: '3',
        spread_points: '0.9',
        slippage_points: '0.19',
        spread: '0.9',
        slippage: '0.38',
        commission: '0',
        funding_per_night: q.get('side') === 'short' ? '-0.1567' : '1.1567',
        funding: q.get('side') === 'short' ? '-0.16' : '1.16',
        total: '2.44',
        total_points: '2.44',
        total_account: '2.44',
        as_of: `${q.get('at')}T23:59:59Z`,
      })
    }),
  )
})
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

const settle = async () => {
  // primero llegan los instrumentos; después corre la espera antes de preguntar
  for (let i = 0; i < 3; i++)
    await act(async () => {
      await vi.advanceTimersByTimeAsync(200)
    })
}

describe('financiación nocturna (lección 2.2, #925)', () => {
  it('pide al motor con el día elegido y muestra su respuesta', async () => {
    render(<FundingWidget />)
    await settle()
    const q = asked.at(-1)!
    expect(Object.fromEntries(q)).toEqual({
      instrument_id: instruments.default_instrument,
      side: 'long',
      size: '1',
      nights: '1',
      price: '6000',
      at: '2026-11-29',
    })
    expect(screen.getByText('Tipo de referencia vigente el 2026-11-29')).toBeInTheDocument()
    expect(screen.getByText('3,94 %')).toBeInTheDocument()
    expect(screen.getByText('+1,16')).toBeInTheDocument()

    fireEvent.click(screen.getByRole('button', { name: 'Corto' }))
    fireEvent.change(screen.getByRole('slider', { name: /Noches/ }), { target: { value: '7' } })
    fireEvent.change(screen.getByLabelText('Día del tipo de referencia'), {
      target: { value: '2025-03-14' },
    })
    await settle()
    expect(Object.fromEntries(asked.at(-1)!)).toMatchObject({
      side: 'short',
      nights: '7',
      at: '2025-03-14',
    })
    expect(screen.getByText('−0,16')).toBeInTheDocument()
  })

  it('un día que no terminó o un precio malo no se piden; sin motor no inventa', async () => {
    render(<FundingWidget />)
    await settle()
    const before = asked.length
    fireEvent.change(screen.getByLabelText('Día del tipo de referencia'), {
      target: { value: '2026-11-30' },
    })
    await settle()
    expect(asked).toHaveLength(before)
    expect(screen.getByRole('alert')).toHaveTextContent('un día que ya terminó')

    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('sin tipo', { status: 409 })),
    )
    fireEvent.change(screen.getByLabelText('Día del tipo de referencia'), {
      target: { value: '2026-11-20' },
    })
    await settle()
    expect(screen.getByRole('alert')).toHaveTextContent('No se pudo calcular en el motor')
  })
})
