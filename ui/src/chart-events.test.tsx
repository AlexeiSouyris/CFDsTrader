import { fireEvent, render, screen, within } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { LiquidityChart } from '@/components/ui/liquidity-chart'
import {
  chartEventsUrl,
  EVENT_KINDS,
  groupByBar,
  loadKinds,
  saveKinds,
  type EventKindState,
} from '@/lib/chart-events'
import type { ChartEvent, GatewayChartEvents } from '@/lib/chart-events-contracts'
import { chartBars } from '@/lib/liquidity-bars'
import { LIQUIDITY_US100 as DATA } from '@/mocks'

const ALL = Object.fromEntries(EVENT_KINDS.map((k) => [k.id, true])) as EventKindState

const ev = (over: Partial<ChartEvent> & Pick<ChartEvent, 'id' | 'available_at'>): ChartEvent => ({
  kind: 'macro_release',
  title: 'CPI m/m',
  detail: 'US · impacto alto',
  source: 'Forex Factory',
  source_url: null,
  macro: null,
  move: null,
  ...over,
})

// velas de 15 min: 10:00–10:15, 10:15–10:30, 10:30–10:45 y, tras un hueco, 13:00–13:15
const t = (s: string) => Date.parse(`2026-11-27T${s}:00Z`)
const STARTS = [t('10:00'), t('10:15'), t('10:30'), t('13:00')]
const ENDS = [t('10:15'), t('10:30'), t('10:45'), t('13:15')]

describe('en qué vela va cada evento (#1034)', () => {
  it('en la vela abierta al publicarse; justo al cierre, en la siguiente', () => {
    const groups = groupByBar(
      [
        ev({ id: 'a', available_at: '2026-11-27T10:05:00Z' }),
        ev({ id: 'b', available_at: '2026-11-27T10:15:00Z' }),
        ev({ id: 'c', available_at: '2026-11-27T10:20:00Z', kind: 'gdelt_spike' }),
      ],
      STARTS,
      ENDS,
      ALL,
    )
    expect(groups.map((g) => [g.index, g.events.map((e) => e.id)])).toEqual([
      [0, ['a']],
      [1, ['b', 'c']],
    ])
  })

  it('con el mercado cerrado, en la vela que abre después; fuera de las velas, no se dibuja', () => {
    const groups = groupByBar(
      [
        ev({ id: 'hueco', available_at: '2026-11-27T11:30:00Z' }),
        ev({ id: 'antes', available_at: '2026-11-27T09:00:00Z' }),
        ev({ id: 'despues', available_at: '2026-11-27T13:15:00Z' }),
      ],
      STARTS,
      ENDS,
      ALL,
    )
    expect(groups).toEqual([{ index: 3, events: [expect.objectContaining({ id: 'hueco' })] }])
  })

  it('un tipo apagado no se dibuja', () => {
    const groups = groupByBar(
      [ev({ id: 'a', available_at: '2026-11-27T10:05:00Z' })],
      STARTS,
      ENDS,
      { ...ALL, macro_release: false },
    )
    expect(groups).toEqual([])
  })

  it('el pedido no pasa del tope de días del gateway', () => {
    const url = new URL(
      chartEventsUrl({
        instrument: 'US500',
        timeframe: '1d',
        source: 'ig',
        from: '2025-01-01T00:00:00Z',
        to: '2026-11-27T00:00:00Z',
      }),
      'http://x',
    )
    expect(url.pathname).toBe('/api/v1/chart/events')
    expect(url.searchParams.get('from')).toBe('2026-07-30T00:00:00.000Z')
    expect(url.searchParams.get('source')).toBe('ig')
  })
})

describe('qué tipos se ven, guardado en el navegador (#1034)', () => {
  afterEach(() => vi.restoreAllMocks())

  it('se guarda y se lee; sin almacenamiento, se ven todos', () => {
    saveKinds({ ...ALL, gdelt_spike: false })
    expect(loadKinds().gdelt_spike).toBe(false)
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new Error('bloqueado')
    })
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('bloqueado')
    })
    expect(loadKinds()).toEqual(ALL)
    expect(() => saveKinds(ALL)).not.toThrow()
  })
})

describe('marcas sobre el gráfico (#1034)', () => {
  afterEach(() => {
    vi.unstubAllGlobals()
    localStorage.clear()
  })

  it('muestra la marca, la ventana con sorpresa y movimiento, y el menú la apaga', async () => {
    const bars = chartBars(DATA)
    const bar = bars[bars.length - 6]
    const at = new Date(Date.parse(bar.start) + 60_000).toISOString()
    const reply: GatewayChartEvents = {
      instrument_id: 'US100',
      timeframe: '15m',
      source: 'ig',
      from: bars[0].start,
      to: bars[bars.length - 1].end,
      as_of: bars[bars.length - 1].end,
      generated_at: bars[bars.length - 1].end,
      move_bars: [1, 4],
      truncated: false,
      events: [
        ev({
          id: 'macro_release:forex_factory:US:CPI m/m',
          available_at: at,
          source_url: 'https://api.bls.gov/x',
          macro: {
            country: 'US',
            impact: 'high',
            forecast_raw: '0.3%',
            previous_raw: '0.2%',
            surprise: {
              series_id: 'CUSR0000SA0',
              reference_period: '2026-10',
              unit: 'percent',
              actual: '0.4',
              consensus: '0.3',
              surprise: '0.1',
              consensus_seen_at: at,
              released_at: at,
              retrieved_at: at,
              source_url: 'https://api.bls.gov/x',
            },
            no_surprise_reason: null,
          },
          move: {
            reference_end: bar.start,
            reference_close: '20000',
            after: [{ bars: 1, end: bar.end, close: '20010', change: '10', change_pct: '0.05' }],
          },
        }),
      ],
    }
    const fetchMock = vi.fn(
      async () => new Response(JSON.stringify(reply), { status: 200 }) as Response,
    )
    vi.stubGlobal('fetch', fetchMock)
    render(
      <LiquidityChart
        instrument="US100"
        bars={bars}
        levels={DATA.levels}
        fvgs={DATA.fvgs}
        imbalance={DATA.imbalance}
        events={{ instrument: 'US100', timeframe: '15m', source: 'ig' }}
      />,
    )
    const mark = await screen.findByRole('button', { name: /Evento: CPI m\/m/ })
    const called = fetchMock.mock.calls
      .map((c) => String((c as unknown[])[0]))
      .find((u) => u.startsWith('/api/v1/chart/events'))
    const url = new URL(called ?? '', 'http://x')
    expect(url.searchParams.get('instrument')).toBe('US100')
    expect(url.searchParams.get('from')).toBe(new Date(bars[0].start).toISOString())

    fireEvent.click(mark)
    const dialog = screen.getByRole('dialog', { name: 'Eventos de esta vela' })
    expect(within(dialog).getByText('CPI m/m')).toBeInTheDocument()
    expect(dialog.querySelector('[data-surprise]')).toHaveTextContent('+0,1 pp')
    expect(dialog.querySelector('[data-event-move]')).toHaveTextContent('+10 (+0,05 %)')
    expect(within(dialog).getByRole('link', { name: /Fuente: Forex Factory/ })).toHaveAttribute(
      'href',
      'https://api.bls.gov/x',
    )
    expect(within(dialog).getByRole('link', { name: /calendario en Noticias/ })).toHaveAttribute(
      'href',
      '#noticias',
    )
    expect(dialog).toHaveTextContent(/Contexto, no señal/)

    fireEvent.click(screen.getByRole('button', { name: /^Eventos/ }))
    fireEvent.click(screen.getByRole('checkbox', { name: /Datos del calendario/ }))
    expect(screen.queryByRole('button', { name: /Evento: CPI m\/m/ })).toBeNull()
    expect(loadKinds().macro_release).toBe(false)
  })

  it('sin `events`, el gráfico no pide eventos ni muestra el menú', () => {
    const fetchMock = vi.fn()
    vi.stubGlobal('fetch', fetchMock)
    render(
      <LiquidityChart
        instrument="US100"
        bars={chartBars(DATA)}
        levels={DATA.levels}
        fvgs={DATA.fvgs}
        imbalance={DATA.imbalance}
      />,
    )
    expect(
      fetchMock.mock.calls.some((c) => String((c as unknown[])[0]).includes('/chart/events')),
    ).toBe(false)
    expect(screen.queryByRole('button', { name: /^Eventos/ })).toBeNull()
  })
})
