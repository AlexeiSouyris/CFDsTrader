import { fireEvent, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { EventStudyPanel } from '@/components/ui/event-study-panel'
import type { GatewayEventStudy } from '@/lib/analytics-contracts'

const path = (v: string) => Array.from({ length: 3 }, () => v)

/** Respuesta inventada con la forma de `gateway_event_study.v1` (no son datos reales). */
const BODY: GatewayEventStudy = {
  as_of: '2026-12-01T12:00:00Z',
  label: 'descriptivo, no es una prueba de hipótesis',
  oos_from: '2025-11-01T00:00:00Z',
  hours: 3,
  band_low_pct: 25,
  band_high_pct: 75,
  min_events: 10,
  studies: [
    {
      id: 'fomc_statement',
      kind: 'fomc',
      title: 'Comunicado del FOMC (novedad del texto)',
      positive_label: 'alta novedad',
      negative_label: 'baja novedad',
      results: [
        {
          instrument_id: 'US500',
          positive: { n: 31, mean: path('0.125'), low: path('-0.5'), high: path('0.7') },
          negative: { n: 4, mean: [], low: [], high: [] },
        },
      ],
    },
    {
      id: 'US:CPI m/m',
      kind: 'calendar',
      title: 'CPI m/m (US)',
      positive_label: 'dato mayor que el consenso',
      negative_label: 'dato menor que el consenso',
      results: [
        {
          instrument_id: 'US500',
          positive: { n: 0, mean: [], low: [], high: [] },
          negative: { n: 0, mean: [], low: [], high: [] },
        },
      ],
    },
  ],
}

afterEach(() => vi.unstubAllGlobals())

describe('Estudio de evento (#1038)', () => {
  it('muestra n de cada lado, el corte del fuera de muestra y no dibuja muestras chicas', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(JSON.stringify(BODY), { status: 200 })),
    )
    const { container } = render(<EventStudyPanel />)
    expect(
      await screen.findByText('descriptivo, no es una prueba de hipótesis'),
    ).toBeInTheDocument()
    expect(screen.getByText('n = 31')).toBeInTheDocument()
    expect(screen.getByText(/promedio al final \+0,125 %/)).toBeInTheDocument()
    expect(screen.getByText(/menos de 10 eventos: no se dibuja/)).toBeInTheDocument()
    expect(container.querySelector('[data-side="positive"]')).not.toBeNull()
    expect(container.querySelector('[data-side="negative"]')).toBeNull()
    expect(screen.getByText(/fuera de muestra no se toca/)).toBeInTheDocument()
    fireEvent.change(screen.getByRole('combobox', { name: 'Publicación' }), {
      target: { value: 'US:CPI m/m' },
    })
    expect(screen.getAllByText('sin eventos')).toHaveLength(2)
  })
})
