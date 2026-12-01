import { fireEvent, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import type { WhatIfImpact, WhatIfReport } from '@/lib/whatif-api'
import { WhatIfView } from '@/views/whatif'

/** Respuestas inventadas con la forma de los contratos (no son datos reales). */
const REPORT: WhatIfReport = {
  config_version: 1,
  computed_at: '2026-12-01T12:00:00Z',
  horizons: [0, 5],
  percentiles: [10, 50, 90],
  min_episodes: 10,
  min_gap_sessions: 10,
  out_of_sample: [],
  shocks: [
    {
      id: 'vix_up_25',
      kind: 'vix',
      direction: 'up',
      threshold: '25',
      unit: 'pct',
      label: 'VIX +25 % o más en un día',
      series_id: 'vix_daily:VIX',
      episodes: [{ day: '2020-02-24', known_at: '2020-02-25T13:30:00Z', value: '46.5' }],
      targets: [
        {
          instrument_id: 'US100',
          series_id: 'daily_candles:US100.FUT',
          horizons: [
            { horizon: 0, n: 16, insufficient: false, percentiles: [], positive_pct: null },
            {
              horizon: 5,
              n: 16,
              insufficient: false,
              percentiles: [
                { p: 10, move_pct: '-6.5' },
                { p: 50, move_pct: '-1.75' },
                { p: 90, move_pct: '2' },
              ],
              positive_pct: '31.25',
            },
          ],
        },
        {
          instrument_id: 'DE40',
          series_id: 'daily_candles:DE40',
          horizons: [{ horizon: 5, n: 6, insufficient: true, percentiles: [], positive_pct: null }],
        },
      ],
    },
  ],
}

const IMPACT: WhatIfImpact = {
  shock_id: 'vix_up_25',
  label: 'VIX +25 % o más en un día',
  horizon: 5,
  report_computed_at: '2026-12-01T12:00:00Z',
  as_of: '2026-12-01T11:00:00Z',
  equity: '10000',
  max_daily_loss_pct: '3',
  daily_loss_used_pct: '1',
  positions: [
    {
      position_id: 'p1',
      instrument_id: 'US100',
      side: 'long',
      size: '2',
      last: '20000',
      stop: '19500',
      stop_distance_pct: '2.5',
      n: 16,
      insufficient: false,
      scenarios: [],
    },
  ],
  totals: [
    {
      p: 10,
      pl_change: '-2600',
      pl_change_with_stops: '-1000',
      daily_loss_after_pct: '27',
      breaches_daily_loss: true,
      margin: '935',
    },
  ],
}

afterEach(() => vi.unstubAllGlobals())

describe('¿Y si…?', () => {
  it('muestra percentiles con n, marca lo insuficiente y pide el efecto en paper al motor', async () => {
    const calls: { url: string; body?: string }[] = []
    vi.stubGlobal(
      'fetch',
      vi.fn(async (url: string, init?: RequestInit) => {
        calls.push({ url, body: init?.body as string | undefined })
        const body = init?.method === 'POST' ? IMPACT : REPORT
        return new Response(JSON.stringify(body), { status: 200 })
      }),
    )
    render(<WhatIfView />)
    expect(await screen.findByText('VIX +25 % o más en un día: 1 episodios')).toBeInTheDocument()
    expect(screen.getByText('−6,5 %')).toBeInTheDocument()
    expect(screen.getByText('6 · datos insuficientes')).toBeInTheDocument()
    expect(screen.getByText(/no dice qué va a pasar/)).toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: /Calcular el efecto/ }))
    expect(await screen.findByText(/supera el límite diario/)).toBeInTheDocument()
    const post = calls.find((c) => c.url === '/api/v1/whatif/impact')
    expect(JSON.parse(post!.body!)).toEqual({ shock_id: 'vix_up_25', horizon: 5 })
  })

  it('sin informe guardado lo dice y no inventa nada', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('todavía no hay un informe', { status: 503 })),
    )
    render(<WhatIfView />)
    expect(await screen.findByRole('alert')).toHaveTextContent('todavía no tiene el dato')
  })
})
