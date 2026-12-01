import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { bucketLabel, evenSplit, type CrisisCatalog, type CrisisView as V } from '@/lib/crisis-api'
import { CrisisView } from '@/views/crisis'

/** Respuestas inventadas con la forma de los contratos (no son datos reales). */
const CATALOG: CrisisCatalog = {
  version: 1,
  pass: { min_brier_skill: '0', require_all_answered: true, provisional: true },
  events: [
    {
      id: 'evento-a',
      title: 'Evento A',
      summary: 'Resumen A',
      show_from: '2019-09-03T00:00:00Z',
      series: [{ instrument_id: 'US500', timeframe: '1h' }],
      checkpoints: 1,
      available: true,
      reason: null,
    },
    {
      id: 'evento-b',
      title: 'Evento B',
      summary: 'Resumen B',
      show_from: '2019-09-03T00:00:00Z',
      series: [{ instrument_id: 'CL', timeframe: '1d' }],
      checkpoints: 1,
      available: false,
      reason: 'no hay velas guardadas de CL 1d',
    },
  ],
  sources: [{ id: 'gdelt', name: 'GDELT', first_available_at: null, note: 'Sin historia.' }],
}

const VIEW: V = {
  session_id: 'cx-0000000000000001',
  event_id: 'evento-a',
  title: 'Evento A',
  checkpoint_index: 0,
  checkpoints: 1,
  at: '2019-09-15T21:30:00Z',
  finished: false,
  series: [
    {
      instrument_id: 'US500',
      timeframe: '1h',
      bars: [
        {
          start: '2019-09-13T19:00:00Z',
          end: '2019-09-13T20:00:00Z',
          open: '1',
          high: '1',
          low: '1',
          close: '3007.5',
        },
      ],
    },
  ],
  info: [{ at: '2019-09-14T21:00:00Z', source: 'briefing', text: 'Algo pasó.', value: null }],
  questions: [
    {
      id: 'evento-a.1.1',
      instrument_id: 'US500',
      timeframe: '1h',
      horizon_bars: 24,
      base_close: '3007.5',
      buckets: [
        { lower_pct: null, upper_pct: '-1' },
        { lower_pct: '-1', upper_pct: '1' },
        { lower_pct: '1', upper_pct: null },
      ],
    },
  ],
}

function mockFetch() {
  const calls: { url: string; body?: string }[] = []
  vi.stubGlobal(
    'fetch',
    vi.fn(async (url: string, init?: RequestInit) => {
      calls.push({ url, body: init?.body as string | undefined })
      const body =
        init?.method === 'POST'
          ? url.endsWith('/forecast')
            ? { ...VIEW, checkpoint_index: 1, finished: true, questions: [] }
            : VIEW
          : CATALOG
      return new Response(JSON.stringify(body), { status: 200 })
    }),
  )
  return calls
}

afterEach(() => vi.unstubAllGlobals())

describe('examen de crisis', () => {
  it('reparte parejo y nombra los tramos', () => {
    expect(evenSplit(3)).toEqual([34, 33, 33])
    expect(evenSplit(5).reduce((a, b) => a + b, 0)).toBe(100)
    expect(bucketLabel({ lower_pct: null, upper_pct: '-0.5' })).toBe('< −0,5 %')
    expect(bucketLabel({ lower_pct: '2', upper_pct: null })).toBe('≥ 2 %')
  })

  it('lista los eventos, dice por qué uno no está y manda una distribución que suma 100', async () => {
    const calls = mockFetch()
    render(<CrisisView />)
    expect(await screen.findByText('Evento A')).toBeInTheDocument()
    expect(screen.getByText(/no hay velas guardadas de CL 1d/)).toBeInTheDocument()
    expect(screen.getByText(/a confirmar por el dueño/)).toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: 'Empezar' }))
    expect(await screen.findByText('Algo pasó.')).toBeInTheDocument()
    const inputs = screen.getAllByRole('spinbutton')
    fireEvent.change(inputs[0], { target: { value: '50' } })
    expect(screen.getByRole('button', { name: 'Enviar y seguir' })).toBeDisabled()
    fireEvent.change(inputs[1], { target: { value: '17' } })
    const send = screen.getByRole('button', { name: 'Enviar y seguir' })
    expect(send).toBeEnabled()
    fireEvent.click(send)
    await waitFor(() => expect(calls.some((c) => c.url.endsWith('/forecast'))).toBe(true))
    const sent = JSON.parse(calls.find((c) => c.url.endsWith('/forecast'))!.body!)
    expect(sent).toEqual({
      checkpoint_index: 0,
      forecasts: [{ question_id: 'evento-a.1.1', probabilities_pct: [50, 17, 33] }],
    })
    expect(await screen.findByRole('button', { name: 'Ver la nota' })).toBeInTheDocument()
  })
})
