import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { AbsorptionPanel } from '@/components/ui/absorption-panel'
import { absorptionMarks, levelText, type AbsorptionView } from '@/lib/absorption'
import { LIQUIDITY_US100 as DATA } from '@/mocks'
import { LiquidityContent } from '@/views/liquidity'

const PARAMS = {
  median_bars: 20,
  min_relative_volume: '2',
  max_range_atr: '0.5',
  atr_period: 14,
  touch_tolerance_atr: '0.1',
  confirm_bars: 3,
}

/** Respuesta del motor de ejemplo (no son cotizaciones), con volumen de futuros. */
const VIEW: AbsorptionView = {
  instrument_id: 'US100',
  source: 'futures',
  timeframe: '15m',
  as_of: '2024-01-10T17:00:00Z',
  volume: true,
  provisional: true,
  params: PARAMS,
  events: [
    {
      start: '2024-01-10T15:00:00Z',
      side: 'support',
      relative_volume: '3.2',
      range_atr: '0.36',
      high: '5985',
      low: '5980',
      close: '5984',
      levels: [
        { origin: 'liquidity', kind: 'pdl', price: '5980' },
        { origin: 'pivot', kind: 'support', price: '5980.5' },
      ],
      confirmation: 'confirmed',
      resolved_at: '2024-01-10T15:30:00Z',
    },
    {
      start: '2024-01-10T16:30:00Z',
      side: 'resistance',
      relative_volume: '2',
      range_atr: '0.5',
      high: '6010',
      low: '6004',
      close: '6005',
      levels: [{ origin: 'session', kind: 'or_high', price: '6010' }],
      confirmation: 'pending',
      resolved_at: null,
    },
  ],
}

const NO_DATA: AbsorptionView = {
  ...VIEW,
  source: 'ig',
  as_of: null,
  volume: false,
  events: [],
}

describe('Absorción aproximada (#916)', () => {
  afterEach(() => {
    cleanup()
    vi.unstubAllGlobals()
  })

  it('avisa que es educativa y provisoria, con los valores y el enlace a la 11.4', () => {
    render(<AbsorptionPanel view={VIEW} />)
    const note = screen.getByRole('complementary', { name: 'Aviso de la absorción' })
    expect(note).toHaveTextContent('no es una señal de operar')
    expect(note).toHaveTextContent('todavía no aprobó')
    expect(note).toHaveTextContent('Volumen ≥ 2 × la mediana de 20 velas')
    expect(note).toHaveTextContent('rango ≤ 0.5 ATR(14)')
    expect(screen.getByRole('link', { name: 'Ver la lección 11.4' })).toBeInTheDocument()
    expect(note).not.toHaveTextContent('Sin datos')
  })

  it('lista lo que marcó el motor, de la más nueva a la más vieja', () => {
    render(<AbsorptionPanel view={VIEW} />)
    const rows = screen.getAllByRole('row').slice(1)
    expect(rows).toHaveLength(2)
    expect(rows[0]).toHaveTextContent('en resistencia')
    expect(rows[0]).toHaveTextContent('OR HIGH 6010 · sesión')
    expect(rows[0]).toHaveTextContent('pendiente')
    expect(rows[1]).toHaveTextContent('3.2×')
    expect(rows[1]).toHaveTextContent('0.36 ATR')
    expect(rows[1]).toHaveTextContent('PDL 5980 · liquidez; soporte 5980.5 · pivotes')
    expect(rows[1]).toHaveTextContent('giró')
  })

  it('con el CFD de IG dice «sin datos» y no inventa nada', () => {
    render(<AbsorptionPanel view={NO_DATA} />)
    expect(screen.getByText(/Sin datos:/)).toBeInTheDocument()
    expect(screen.queryByRole('table')).toBeNull()
  })

  it('marca en el gráfico el extremo de cada vela, al cierre', () => {
    expect(absorptionMarks(VIEW).map(({ at, side, price }) => ({ at, side, price }))).toEqual([
      { at: '2024-01-10T15:15:00Z', side: 'support', price: '5980' },
      { at: '2024-01-10T16:45:00Z', side: 'resistance', price: '6010' },
    ])
    expect(levelText({ origin: 'liquidity', kind: 'session_high_ny', price: '1' })).toBe(
      'SESSION HIGH NY 1 · liquidez',
    )
  })

  it('en Liquidez se pide solo si el usuario la prende, con la fuente de la vista', async () => {
    const fetch = vi.fn(async () => new Response(JSON.stringify(NO_DATA), { status: 200 }))
    vi.stubGlobal('fetch', fetch)
    render(<LiquidityContent data={DATA} />)
    expect(screen.getByText(/Absorción aproximada: mucho volumen/)).toBeInTheDocument()
    const calls = () =>
      fetch.mock.calls.filter((c) => String((c as unknown[])[0]).startsWith('/api/v1/absorption'))
    expect(calls()).toHaveLength(0)
    fireEvent.click(screen.getByRole('checkbox', { name: /Mostrar la absorción/ }))
    await waitFor(() => expect(calls()).toHaveLength(1))
    expect(String((calls()[0] as unknown[])[0])).toMatch(
      /^\/api\/v1\/absorption\?instrument=US100&source=/,
    )
    await waitFor(() => expect(screen.getAllByText(/Sin datos:/).length).toBeGreaterThan(0))
  })

  it('no aparece fuera de 15 m', () => {
    render(<LiquidityContent data={{ ...DATA, timeframe: '1h' }} />)
    expect(screen.queryByText(/Absorción aproximada: mucho volumen/)).toBeNull()
  })
})
