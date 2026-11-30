import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { BruniPractice, BruniResult } from '@/components/ui/replay-bruni'
import type { BruniGrade } from '@/lib/replay-contracts'

const LENS = {
  instrument_id: 'US100',
  source: 'replay',
  timeframe: '15m',
  volume: true,
  profile: true,
  rules: {
    body_points: '15',
    min_valid_in_zone: 3,
    target_r_a: '1.5',
    trigger_margin_points: '1.5',
    volume_sma: 20,
    value_area: '0.7',
    target_r_c: '2',
  },
  candles: [
    {
      index: 299,
      structure: { current: 'long', peripheral: null },
      profile: null,
      a: {
        side: null,
        conditions: {
          two_candles: 'not_applicable',
          both_valid: 'not_applicable',
          body: 'not_applicable',
          structure: 'not_applicable',
          window: 'not_applicable',
          warmup: 'met',
        },
        setup: false,
        stop: null,
      },
      c: Object.fromEntries(
        ['long', 'short'].map((k) => [
          k,
          {
            conditions: Object.fromEntries(
              [
                'window',
                'structure',
                'displacement',
                'value_area_return',
                'structure_intact',
                'close_beyond_previous',
                'close_beyond_value_area',
                'volume',
                'first_or_reentry',
                'strong_data',
                'room',
                'warmup',
              ].map((c) => [c, 'met']),
            ),
            setup: false,
            extreme: null,
            stop: null,
          },
        ]),
      ),
    },
  ],
}

describe('práctica de las reglas de Bruni en el replay (#968)', () => {
  afterEach(() => {
    cleanup()
    vi.unstubAllGlobals()
  })

  it('manda el juicio del alumno con el lado y solo lo que respondió', async () => {
    const fetch = vi.fn(async (_url: string, init?: RequestInit) => {
      const body = JSON.parse(String(init?.body)) as object
      return new Response(JSON.stringify({ judgement_id: 1, cursor: 299, ...body }), {
        status: 200,
      })
    })
    vi.stubGlobal('fetch', fetch)
    render(<BruniPractice sessionId="rp-1" cursor={299} exam busy={false} />)
    // en el examen la lente no se ofrece
    expect(screen.queryByRole('checkbox', { name: /Ver la lente/ })).toBeNull()
    fireEvent.change(screen.getByRole('combobox', { name: /volumen es «eficiente»/ }), {
      target: { value: 'Sí' },
    })
    fireEvent.change(screen.getByRole('combobox', { name: /setup completo/ }), {
      target: { value: 'No' },
    })
    fireEvent.click(screen.getByRole('button', { name: 'Guardar el juicio' }))
    await waitFor(() => expect(screen.getByText(/1 juicio guardado/)).toBeInTheDocument())
    const [url, init] = fetch.mock.calls[0]
    expect(url).toBe('/api/v1/academy/replay/rp-1/judgements')
    expect(JSON.parse(String(init?.body))).toEqual({
      side: 'long',
      answers: { volume: true, setup: false },
    })
  })

  it('en una práctica muestra la lente del motor en la vela del cursor', async () => {
    const fetch = vi.fn(async () => new Response(JSON.stringify(LENS), { status: 200 }))
    vi.stubGlobal('fetch', fetch)
    render(<BruniPractice sessionId="rp-1" cursor={299} exam={false} busy={false} />)
    fireEvent.click(screen.getByRole('checkbox', { name: /Ver la lente/ }))
    await waitFor(() =>
      expect(screen.getByRole('complementary', { name: 'Aviso de la lente Bruni' })).toBeVisible(),
    )
    expect(String((fetch.mock.calls[0] as unknown[])[0])).toBe('/api/v1/academy/replay/rp-1/lens')
    expect(screen.getAllByText('Sin setup completo en esta vela').length).toBe(3)
  })

  it('al terminar muestra cada respuesta contra el motor y que lo «sin datos» no cuenta', () => {
    const grade: BruniGrade = {
      judged: 1,
      counted: 1,
      correct: 1,
      accuracy_pct: '100',
      judgements: [
        {
          judgement_id: 1,
          cursor: 299,
          side: 'long',
          answers: [
            { key: 'structure', answer: true, engine: 'met', correct: true },
            { key: 'volume', answer: true, engine: 'no_data', correct: null },
          ],
        },
      ],
    }
    render(<BruniResult grade={grade} />)
    expect(screen.getByText(/1 de 1 respuestas bien/)).toBeInTheDocument()
    expect(screen.getByText(/→ no cuenta/)).toBeInTheDocument()
    expect(
      screen.getByRole('complementary', { name: 'Aviso de la lente Bruni' }),
    ).toHaveTextContent('no pasaron')
  })
})
