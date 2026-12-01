import { render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { TerminalEnergy } from '@/components/ui/terminal-energy'
import type { GatewayEnergy } from '@/lib/energy-contracts'

/** Respuesta inventada con la forma de `gateway_energy.v1` (no son datos reales). */
const ENERGY: GatewayEnergy = {
  as_of: '2026-11-26T16:00:00Z',
  source: 'U.S. Energy Information Administration',
  series: [
    {
      series_id: 'PET.WCESTUS1.W',
      title: 'Weekly U.S. Ending Stocks excluding SPR of Crude Oil',
      report: 'wpsr',
      unit: 'thousand_barrels',
      points: [
        {
          period_end: '2026-11-13',
          value: '431165.5',
          vintage: 'revised',
          released_at: '2026-11-18T15:30:00Z',
          retrieved_at: '2026-11-18T15:32:00Z',
          change: null,
        },
        {
          period_end: '2026-11-20',
          value: '430000',
          vintage: 'first',
          released_at: '2026-11-25T15:30:00Z',
          retrieved_at: '2026-11-25T15:32:00Z',
          change: '-1165.5',
        },
      ],
    },
    {
      series_id: 'NG.NW2_EPG0_SWO_R48_BCF.W',
      title: 'Lower 48 States Natural Gas Working Underground Storage',
      report: 'wngsr',
      unit: 'bcf',
      points: [
        {
          period_end: '2026-11-13',
          value: '3900',
          vintage: 'revised',
          released_at: null,
          retrieved_at: '2026-11-29T22:50:00Z',
          change: null,
        },
      ],
    },
    {
      series_id: 'PET.WCSSTUS1.W',
      title: 'Weekly U.S. Ending Stocks of Crude Oil in SPR',
      report: 'wpsr',
      unit: 'thousand_barrels',
      points: [],
    },
  ],
}

const answer = (status: number, body: unknown) =>
  vi.fn(async () =>
    status === 200
      ? new Response(JSON.stringify(body), { status })
      : new Response('error', { status }),
  ) as unknown as typeof fetch

afterEach(() => vi.unstubAllGlobals())

describe('Energía semanal de la EIA (#882)', () => {
  it('muestra el último valor de cada serie tal cual, con el cambio rotulado como cálculo nuestro', async () => {
    const fetch = answer(200, ENERGY)
    vi.stubGlobal('fetch', fetch)
    render(<TerminalEnergy />)
    const crude = await screen.findByRole('row', { name: /excluding SPR of Crude Oil/ })
    expect(crude).toHaveTextContent('430.000')
    expect(crude).toHaveTextContent('−1.165,5')
    expect(crude.querySelector('time')).toHaveAttribute('dateTime', '2026-11-25T15:30:00Z')
    expect(
      screen.getByRole('columnheader', { name: /Cambio semanal.*cálculo nuestro/ }),
    ).toBeVisible()
    expect(fetch).toHaveBeenCalledWith('/api/v1/energy', expect.anything())
  })

  it('dice cuándo no hay hora de publicación, qué es revisado y qué serie no tiene datos', async () => {
    vi.stubGlobal('fetch', answer(200, ENERGY))
    render(<TerminalEnergy />)
    const gas = await screen.findByRole('row', { name: /Natural Gas/ })
    expect(gas).toHaveTextContent('sin hora documentada')
    expect(gas).toHaveTextContent('(revisado)')
    expect(gas).toHaveTextContent('—')
    expect(screen.getByRole('row', { name: /in SPR/ })).toHaveTextContent('sin datos guardados')
  })

  it('cita a la EIA con la fecha de publicación más nueva y no lo presenta como señal', async () => {
    vi.stubGlobal('fetch', answer(200, ENERGY))
    const { container } = render(<TerminalEnergy />)
    await screen.findByRole('table')
    const text = container.textContent ?? ''
    expect(text).toContain('Fuente: U.S. Energy Information Administration (25 nov')
    expect(text).toContain('no una señal')
    expect(container.querySelector('img')).toBeNull()
  })

  it('sin gateway lo dice y no inventa datos', async () => {
    vi.stubGlobal('fetch', answer(404, null))
    render(<TerminalEnergy />)
    expect(await eiaStatus()).toHaveTextContent('Sin conexión con el gateway')
    expect(eiaTables()).toHaveLength(0)
  })

  it('con el gateway vacío lo dice', async () => {
    vi.stubGlobal('fetch', answer(200, { ...ENERGY, series: [] }))
    render(<TerminalEnergy />)
    expect(await eiaStatus()).toHaveTextContent('todavía no tiene datos de la EIA')
    expect(eiaTables()).toHaveLength(0)
  })
})

/** Fuera del globo de pasos estrechos (#999) y del panel de buques tanque (#1049). */
const isEia = (el: Element) =>
  el.closest('[data-energy-routes]') === null && el.closest('[data-tankers]') === null

/** El aviso de la EIA. */
async function eiaStatus() {
  const all = await screen.findAllByRole('status')
  const mine = all.filter(isEia)
  expect(mine).toHaveLength(1)
  return mine[0]
}

/** Tablas de la EIA. */
function eiaTables() {
  return screen.queryAllByRole('table').filter(isEia)
}
