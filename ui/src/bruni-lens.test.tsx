import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { BruniLensPanel } from '@/components/ui/bruni-lens-panel'
import { lensMarks, type BruniLens, type LensCandle, type LensStatus } from '@/lib/bruni-lens'
import { LIQUIDITY_US100 as DATA } from '@/mocks'
import { LiquidityContent } from '@/views/liquidity'

const s = (x: LensStatus) => x
const c = (all: LensStatus, over: Partial<Record<string, LensStatus>> = {}) => ({
  window: all,
  structure: all,
  displacement: all,
  value_area_return: all,
  structure_intact: all,
  close_beyond_previous: all,
  close_beyond_value_area: all,
  volume: all,
  first_or_reentry: all,
  strong_data: all,
  room: all,
  warmup: all,
  ...over,
})

function candle(i: number, start: string, setupA = false): LensCandle {
  return {
    index: i,
    start,
    structure: { current: 'long', peripheral: 'long' },
    profile: null,
    a: {
      side: 'long',
      conditions: {
        two_candles: s('met'),
        both_valid: s('met'),
        body: s(setupA ? 'met' : 'not_met'),
        structure: s('met'),
        window: s('met'),
        warmup: s('met'),
      },
      setup: setupA,
      stop: setupA ? '1003.5' : null,
    },
    c: {
      long: {
        conditions: c('met', { volume: 'no_data' }),
        setup: false,
        extreme: null,
        stop: null,
      },
      short: { conditions: c('not_met'), setup: false, extreme: null, stop: null },
    },
  }
}

/** Respuesta del motor de ejemplo (no son cotizaciones): sin volumen, como el CFD de IG. */
const LENS: BruniLens = {
  instrument_id: 'US100',
  source: 'ig',
  timeframe: '15m',
  as_of: '2024-01-10T16:00:00Z',
  volume: false,
  profile: false,
  rules: {
    body_points: '15',
    min_valid_in_zone: 3,
    target_r_a: '1.5',
    trigger_margin_points: '1.5',
    volume_sma: 20,
    value_area: '0.7',
    target_r_c: '2',
  },
  candles: [candle(16, '2024-01-10T15:30:00Z', true), candle(17, '2024-01-10T15:45:00Z')],
}

describe('Lente Bruni (#968)', () => {
  afterEach(() => {
    cleanup()
    vi.unstubAllGlobals()
  })

  it('muestra siempre que es educativa, que sus reglas no pasaron y el enlace a 10.7', () => {
    render(<BruniLensPanel lens={LENS} />)
    const note = screen.getByRole('complementary', { name: 'Aviso de la lente Bruni' })
    expect(note).toHaveTextContent('no es una señal de operar')
    expect(note).toHaveTextContent('no pasaron')
    expect(screen.getByRole('link', { name: 'Ver la lección 10.7' })).toBeInTheDocument()
    // Sin volumen: lo dice, y la condición de volumen sale «sin datos».
    expect(note).toHaveTextContent('no trae volumen')
    expect(screen.getAllByText('sin datos').length).toBeGreaterThan(0)
  })

  it('arranca en la última vela y se mueve de vela en vela con lo que dice el motor', () => {
    render(<BruniLensPanel lens={LENS} />)
    expect(screen.getByText(/2 de 2/)).toBeInTheDocument()
    expect(screen.getAllByText('Sin setup completo en esta vela')).toHaveLength(3)
    fireEvent.click(screen.getByRole('button', { name: '← vela anterior' }))
    expect(screen.getByText(/1 de 2/)).toBeInTheDocument()
    expect(screen.getByText(/Setup completo: stop 1003.5, objetivo 1.5 R/)).toBeInTheDocument()
    // Los textos llevan los valores congelados que manda el motor.
    expect(screen.getByText('Las dos con cuerpo ≥ 15 puntos')).toBeInTheDocument()
  })

  it('marca en el gráfico solo las velas con setup, al cierre de la vela', () => {
    expect(lensMarks(LENS)).toEqual([
      { at: '2024-01-10T15:45:00Z', side: 'long', label: 'setup A de Bruni (educativo)' },
    ])
  })

  it('en Liquidez se pide solo si el usuario la prende, con la fuente de la vista', async () => {
    const fetch = vi.fn(async () => new Response(JSON.stringify(LENS), { status: 200 }))
    vi.stubGlobal('fetch', fetch)
    render(<LiquidityContent data={DATA} />)
    expect(screen.getByText(/Lente Bruni/)).toBeInTheDocument()
    const lensCalls = () =>
      fetch.mock.calls.filter((c) => String((c as unknown[])[0]).startsWith('/api/v1/bruni_lens'))
    expect(lensCalls()).toHaveLength(0)
    fireEvent.click(screen.getByRole('checkbox', { name: /Mostrar la lente/ }))
    await waitFor(() => expect(screen.getByText(/2 de 2/)).toBeInTheDocument())
    expect(String((lensCalls()[0] as unknown[])[0])).toMatch(
      /^\/api\/v1\/bruni_lens\?instrument=US100&source=/,
    )
  })

  it('no aparece en otro instrumento', () => {
    render(<LiquidityContent data={{ ...DATA, instrument_id: 'DE40' }} />)
    expect(screen.queryByText(/Lente Bruni/)).toBeNull()
  })
})
