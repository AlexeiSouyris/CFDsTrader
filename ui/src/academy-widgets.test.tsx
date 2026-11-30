/**
 * Widgets «Interactivo» de las lecciones (#925): mandan al motor lo que se escribe y muestran lo que
 * vuelve, sin hacer cuentas. Las respuestas son de prueba con la forma de los contratos.
 */
import { act, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { AtrPeriod } from '@/components/academy-widgets/atr-period'
import { DailyVolTable } from '@/components/academy-widgets/daily-vol'
import { FvgPlacebo } from '@/components/academy-widgets/fvg-placebo'
import { LosingStreak } from '@/components/academy-widgets/losing-streak'
import { PreRegistration } from '@/components/academy-widgets/pre-registration'
import { RConverter } from '@/components/academy-widgets/r-converter'
import { SweepReplay } from '@/components/academy-widgets/sweep-replay'
import { TrendR016 } from '@/components/academy-widgets/trend-r016'
import { ENGINE_DEBOUNCE_MS } from '@/components/academy-widgets/use-engine'
import { LESSON_WIDGETS } from '@/components/academy-widgets/registry'
import type {
  AlphaBudget,
  AtrSeries,
  DailyVol,
  EdgeFilter,
  FvgReport,
  RMeasures,
  Streak,
  TrendReport,
} from '@/lib/academy-tools'
import { clearRemoteCache } from '@/lib/liquidity-api'

const ok = (body: unknown) => Promise.resolve(new Response(JSON.stringify(body), { status: 200 }))

const R: RMeasures = {
  size_per_point: '2',
  stop_points: '40',
  one_r: '80',
  points: '-40',
  money: '-80',
  r: '-1',
}

const step = (n: number, kill = false) => ({
  n,
  equity_before: '10000',
  drawdown_pct: '0',
  factor: '1',
  risk_pct: '1',
  risk_money: '100',
  equity_after: '9900',
  drawdown_after_pct: '1',
  kill_switch: kill,
})

const STREAK: Streak = {
  equity: '10000',
  risk_per_trade_pct: '1',
  max_drawdown_pct: '15',
  max_daily_loss_pct: '3',
  kill_switch_equity: '8500',
  steps: [step(1), step(2), step(3, true)],
}

let fetchMock: ReturnType<typeof vi.fn>

beforeEach(() => {
  vi.useFakeTimers()
  fetchMock = vi.fn()
  vi.stubGlobal('fetch', fetchMock)
})

afterEach(() => {
  clearRemoteCache()
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

async function settle() {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ENGINE_DEBOUNCE_MS + 10)
  })
}

describe('registro', () => {
  it('las ocho lecciones de la tanda tienen widget', () => {
    expect(Object.keys(LESSON_WIDGETS)).toEqual(
      expect.arrayContaining(['5.2', '5.4', '6.1', '6.3', '7.1', '7.4', '10.2', '10.5']),
    )
  })
})

describe('conversor R (7.1)', () => {
  it('manda el resultado con signo y muestra lo que calcula el motor', async () => {
    fetchMock.mockImplementation(() => ok(R))
    render(<RConverter />)
    fireEvent.change(screen.getByLabelText('Resultado'), { target: { value: '−40' } })
    await settle()
    const url = String(fetchMock.mock.calls.at(-1)![0])
    expect(url).toBe('/api/v1/academy/tools/r?size=2&stop=40&points=-40')
    expect(screen.getByText('−1 R')).toBeTruthy()
    expect(screen.getByText('80,00 €')).toBeTruthy()
  })

  it('en € pide money, y sin datos válidos no pide nada', async () => {
    fetchMock.mockImplementation(() => ok(R))
    render(<RConverter />)
    fireEvent.click(screen.getByRole('button', { name: 'En €' }))
    fireEvent.change(screen.getByLabelText('Resultado'), { target: { value: '200' } })
    await settle()
    expect(String(fetchMock.mock.calls.at(-1)![0])).toContain('money=200')
    fetchMock.mockClear()
    fireEvent.change(screen.getByLabelText('Tamaño (€ por punto)'), { target: { value: '0' } })
    await settle()
    expect(fetchMock).not.toHaveBeenCalled()
    expect(screen.getByText(/mayores que cero/)).toBeTruthy()
  })

  it('si el motor falla lo dice y no muestra números', async () => {
    fetchMock.mockImplementation(() => Promise.resolve(new Response('x', { status: 500 })))
    render(<RConverter />)
    await settle()
    expect(screen.getByRole('alert').textContent).toMatch(/El motor no respondió/)
  })
})

describe('mala racha (7.4)', () => {
  it('muestra los pasos de a uno hasta el kill switch', async () => {
    fetchMock.mockImplementation(() => ok(STREAK))
    render(<LosingStreak />)
    await settle()
    expect(String(fetchMock.mock.calls[0]![0])).toBe('/api/v1/academy/tools/streak?equity=10000')
    expect(screen.getAllByRole('row')).toHaveLength(2)
    fireEvent.click(screen.getByRole('button', { name: 'Otra pérdida' }))
    expect(screen.getAllByRole('row')).toHaveLength(3)
    fireEvent.click(screen.getByRole('button', { name: 'Hasta el kill switch' }))
    expect(screen.getAllByRole('row')).toHaveLength(4)
    expect(screen.getByText(/Salta el kill switch/)).toBeTruthy()
    expect(
      (screen.getByRole('button', { name: 'Otra pérdida' }) as HTMLButtonElement).disabled,
    ).toBe(true)
    fireEvent.click(screen.getByRole('button', { name: 'Empezar de nuevo' }))
    expect(screen.getAllByRole('row')).toHaveLength(2)
  })
})

const INSTRUMENTS = {
  default_instrument: 'US500',
  default_timeframe: '15m',
  timeframes: ['15m'],
  instruments: [
    { id: 'US500', name: 'S&P 500' },
    { id: 'US100', name: 'Nasdaq 100' },
  ],
}

const ind = (day: string, vol: string | null) => ({
  instrument_id: 'US500',
  day,
  published_at: `${day}T21:00:00Z`,
  atr_period: 14,
  atr: '61.5',
  realized_vol_window: 20,
  realized_vol: vol,
})

const DAILY: DailyVol = {
  instrument_id: 'US500',
  atr_period: 14,
  realized_vol_window: 20,
  vol_tercile_years: 3,
  indicators: [ind('2026-11-26', null), ind('2026-11-27', '0.0123')],
  terciles: [
    {
      instrument_id: 'US500',
      day: '2026-11-27',
      published_at: '2026-11-27T21:00:00Z',
      realized_vol_window: 20,
      history_years: 3,
      tercile: 'high',
    },
  ],
}

describe('volatilidad diaria (6.3)', () => {
  it('pide el instrumento por defecto y muestra lo guardado, del más nuevo al más viejo', async () => {
    fetchMock.mockImplementation((url: string) =>
      ok(String(url).startsWith('/api/v1/instruments') ? INSTRUMENTS : DAILY),
    )
    render(<DailyVolTable />)
    await settle()
    await settle()
    const urls = fetchMock.mock.calls.map((c) => String(c[0]))
    expect(urls).toContain('/api/v1/academy/tools/daily_vol?instrument=US500&days=20')
    const rows = screen.getAllByRole('row')
    expect(rows[1]!.textContent).toContain('2026-11-27')
    expect(rows[1]!.textContent).toContain('1,23 %')
    expect(rows[1]!.textContent).toContain('alto')
    expect(rows[2]!.textContent).toContain('—')
    expect(rows[2]!.textContent).toContain('sin tercio')
  })
})

const BUDGET: AlphaBudget = {
  alpha: '0.05',
  initial_wealth: '0.0475',
  start: '2026-11-25',
  max_bet: '0.0125',
  payout: '0.05',
  edge_cost_factor: '2',
  default_ic: '0.05',
  wealth: '0.0475',
  next_bet: '0.0125',
  next_cost: '0.012658',
  wealth_after_next: '0.034842',
  ledger: [
    {
      date: '2026-11-25',
      hypothesis: 'W(0): inicio de la época',
      reference: '#660, #690',
      bet: '—',
      cost: '—',
      payout: '—',
      wealth_before: '—',
      wealth_after: '4,7500 %',
    },
  ],
}

const EDGE: EdgeFilter = {
  ic: '0.05',
  ic_is_default: true,
  sigma_h: '40',
  cost: '2.12',
  edge_cost_factor: '2',
  gross_edge: '2',
  threshold: '4.24',
  passes: false,
}

describe('pre-registro (10.2)', () => {
  it('muestra el libro, el filtro del motor y copia la plantilla', async () => {
    fetchMock.mockImplementation((url: string) =>
      ok(String(url).includes('alpha_budget') ? BUDGET : EDGE),
    )
    const writeText = vi.fn(() => Promise.resolve())
    vi.stubGlobal('navigator', { ...navigator, clipboard: { writeText } })
    render(<PreRegistration />)
    await settle()
    expect(screen.getByText('W(0): inicio de la época')).toBeTruthy()
    expect(screen.getByText('1,2658 %')).toBeTruthy()
    expect(screen.getByText('3,4842 %')).toBeTruthy()
    const urls = fetchMock.mock.calls.map((c) => String(c[0]))
    expect(urls).toContain('/api/v1/academy/tools/edge_filter?sigma=40&cost=2.12')
    expect(screen.getByText(/No pasa/)).toBeTruthy()
    fireEvent.change(screen.getByLabelText(/^Hipótesis/), { target: { value: 'Mi idea' } })
    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: 'Copiar como Markdown' }))
    })
    const md = String((writeText.mock.calls as unknown as string[][])[0]![0])
    expect(md).toContain('## Hipótesis\n\nMi idea')
    expect(md).toContain('W antes 4,7500 %')
    expect(screen.getByText('Copiado.')).toBeTruthy()
  })
})

const candle = (start: string, close: string) => ({
  instrument_id: 'US500',
  timeframe: '15m',
  start,
  open: '100',
  high: '104',
  low: '98',
  close,
  volume: null,
})

const ATR: AtrSeries = {
  instrument_id: 'US500',
  period: 14,
  candles: [candle('2026-11-30T09:30:00Z', '101'), candle('2026-11-30T09:45:00Z', '99.5')],
  atr: [null, '5.25'],
}

describe('ATR con período (6.1)', () => {
  it('cada cambio del deslizador se lo pide al motor', async () => {
    fetchMock.mockImplementation((url: string) =>
      ok(String(url).startsWith('/api/v1/instruments') ? INSTRUMENTS : ATR),
    )
    render(<AtrPeriod />)
    await settle()
    await settle()
    expect(fetchMock.mock.calls.map((c) => String(c[0]))).toContain(
      '/api/v1/academy/tools/atr?instrument=US500&period=14',
    )
    expect(screen.getByText('5,25')).toBeTruthy()
    fireEvent.change(screen.getByLabelText(/Período del ATR/), { target: { value: '30' } })
    await settle()
    expect(String(fetchMock.mock.calls.at(-1)![0])).toBe(
      '/api/v1/academy/tools/atr?instrument=US500&period=30',
    )
  })
})

const month = (m: string, t: string, cum: string) => ({
  month: m,
  trend: t,
  trend_stressed: t,
  hold: '0.01',
  trend_cum: cum,
  trend_stressed_cum: cum,
  hold_cum: '0.0201',
})

const TREND: TrendReport = {
  result_id: 'R016',
  source: 'docs/analysis/2026-11-ronda2-retornos-eur.csv',
  currency: 'EUR',
  series: [
    {
      id: 'cartera',
      trend_mean: '0.0008',
      trend_stressed_mean: '0.0007',
      hold_mean: '0.011',
      months: [month('2013-02', '0.01', '0.01'), month('2013-03', '-0.02', '-0.0102')],
    },
    {
      id: 'US500',
      trend_mean: '-0.001',
      trend_stressed_mean: '-0.002',
      hold_mean: '0.012',
      months: [month('2013-02', '0.02', '0.02')],
    },
  ],
}

describe('R016 (10.5)', () => {
  it('muestra la cartera y cambia de serie sin pedir otra vez', async () => {
    fetchMock.mockImplementation((url: string) =>
      ok(String(url).startsWith('/api/v1/instruments') ? INSTRUMENTS : TREND),
    )
    const { container } = render(<TrendR016 />)
    await settle()
    expect(screen.getByText('+0,080 %')).toBeTruthy()
    expect(container.querySelectorAll('rect')).toHaveLength(2)
    fireEvent.click(screen.getByRole('button', { name: 'S&P 500' }))
    expect(screen.getByText('−0,100 %')).toBeTruthy()
    expect(fetchMock.mock.calls.filter((c) => String(c[0]).includes('trend_r016'))).toHaveLength(1)
  })
})

const bars = Array.from({ length: 60 }, (_, i) => ({
  instrument_id: 'US500',
  timeframe: '15m',
  start: new Date(Date.UTC(2026, 10, 27, 0, 15 * i)).toISOString().replace('.000', ''),
  open: '100',
  high: '102',
  low: '99',
  close: i % 2 ? '101' : '99.5',
  volume: null,
}))

const VIEW = {
  instrument_id: 'US500',
  generated_at: '2026-11-30T10:00:00Z',
  as_of: '2026-11-27T15:00:00Z',
  candles: bars,
  levels: [],
  fvgs: [],
  imbalance: [],
  stats: [],
  analysis: {
    layers: {
      atr_period: 14,
      atr: [],
      pivot_strength: 3,
      pivots: [],
      levels: [],
      doubles: [],
      sweeps: [{ index: 40, side: 'long', level: '99' }],
      structure: [{ index: 45, side: 'short', kind: 'choch', level: '99.5', pivot_index: 30 }],
    },
  },
}

describe('replay de sweeps y estructura (5.2)', () => {
  it('cada evento aparece recién al cierre de la vela que lo confirma', async () => {
    fetchMock.mockImplementation((url: string) =>
      ok(String(url).startsWith('/api/v1/instruments') ? INSTRUMENTS : VIEW),
    )
    const { container } = render(<SweepReplay />)
    await settle()
    await settle()
    expect(fetchMock.mock.calls.map((c) => String(c[0]))).toContain(
      '/api/v1/liquidity?instrument=US500&timeframe=15m',
    )
    // arranca con 40 velas: la 41 (índice 40) todavía no cerró en el replay
    expect(container.querySelectorAll('[data-event]')).toHaveLength(0)
    fireEvent.click(screen.getByRole('button', { name: 'Vela siguiente' }))
    expect(container.querySelectorAll('[data-event="sweep"]')).toHaveLength(1)
    expect(container.querySelectorAll('[data-event="choch"]')).toHaveLength(0)
    fireEvent.click(screen.getByRole('button', { name: '+10 velas' }))
    expect(container.querySelectorAll('[data-event="choch"]')).toHaveLength(1)
    expect(screen.getByText(/Último evento confirmado: CHoCH bajista en la vela 46/)).toBeTruthy()
    fireEvent.click(screen.getByRole('button', { name: 'Empezar de nuevo' }))
    expect(container.querySelectorAll('[data-event]')).toHaveLength(0)
  })
})

const FVG: FvgReport = {
  result_ids: ['R035', 'R036'],
  source: 'docs/analysis/2026-11-programa-5-h51-serie-mensual.csv',
  series: [
    {
      timeframe: '15m',
      votes: true,
      mean: '-0.0233',
      band_low: '-0.049',
      band_high: '0.0027',
      months: [
        { month: '2013-02', d: '0.07' },
        { month: '2013-03', d: '-0.003' },
      ],
      years: [{ year: 2013, mean: '0.0335', months: 2 }],
    },
    {
      timeframe: '1h',
      votes: false,
      mean: '-0.0629',
      band_low: '-0.12',
      band_high: '-0.005',
      months: [{ month: '2013-02', d: '-0.1' }],
      years: [{ year: 2013, mean: '-0.1', months: 1 }],
    },
  ],
}

describe('FVG frente al placebo (5.4)', () => {
  it('muestra la serie del motor y cambia de timeframe', async () => {
    fetchMock.mockImplementation(() => ok(FVG))
    const { container } = render(<FvgPlacebo />)
    await settle()
    expect(String(fetchMock.mock.calls[0]![0])).toBe('/api/v1/academy/tools/fvg_placebo')
    expect(screen.getByText('−0,0233 ATR')).toBeTruthy()
    expect(screen.getByText('2013: +0,033')).toBeTruthy()
    expect(container.querySelector('[data-band]')).toBeTruthy()
    fireEvent.click(screen.getByRole('button', { name: '1h (descriptivo)' }))
    expect(screen.getByText('−0,0629 ATR')).toBeTruthy()
  })
})
