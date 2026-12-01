/**
 * Barrido de variantes (#1028): el SSE se junta mensaje a mensaje (trozos de curva, métricas,
 * resumen), el panel arranca solo al cargar la estrategia (no hay play), muestra la etiqueta de
 * sesgo de selección del motor y abre el detalle de una corrida. La UI no calcula nada.
 */
import { act, fireEvent, render, screen, within } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { sendSpecToReplay } from '@/lib/backtest-replay-api'
import { EMPTY_SWEEP, applySweep, parseSse, ranks, runKey } from '@/lib/backtest-sweep'
import type {
  SweepDetail,
  SweepMessage,
  SweepMetrics,
  SweepOptions,
} from '@/lib/backtest-sweep-contracts'
import type { StrategySpec } from '@/lib/lab-contracts'
import { monthTicks, niceTicks, rankAlpha } from '@/lib/sweep-scale'
import { BacktestSweepPanel } from '@/views/backtest-sweep'

const OPTIONS: SweepOptions = {
  period_days: 730,
  max_markets: 4,
  default_markets: ['US500', 'US100'],
  max_variants: 24,
  source_label: 'futuros CME/Eurex',
  instruments: [
    {
      instrument_id: 'US500',
      first_candle: '2011-01-02T23:00:00Z',
      holdout_start: '2025-11-01T00:00:00Z',
    },
    {
      instrument_id: 'US100',
      first_candle: '2011-01-02T23:00:00Z',
      holdout_start: '2025-11-01T00:00:00Z',
    },
  ],
}

const metrics = (ret: string): SweepMetrics => ({
  trades: 42,
  final_equity: '10500.00',
  total_return: ret,
  max_drawdown: '0.08',
  win_rate: '0.45',
  profit_factor: '1.1',
  months: 24,
  sharpe_monthly: 0.12,
  dsr: 0.03,
  rejected: 3,
})

const VARIANTS = [
  {
    id: 0,
    label: 'base (tal como vino)',
    base: true,
    params: [{ key: 'score.min_score', base: '5', value: '5' }],
  },
  {
    id: 1,
    label: 'score.min_score 6',
    base: false,
    params: [{ key: 'score.min_score', base: '5', value: '6' }],
  },
]

const MESSAGES: SweepMessage[] = [
  {
    type: 'start',
    strategy: { kind: 'engine', label: 'Confluencia del motor (spec §6)' },
    account_currency: 'EUR',
    initial_equity: '10000',
    markets: ['US500', 'US100'],
    variants: VARIANTS,
    n_planned: 4,
    dsr_trials: 365,
    notes: ['Exploratorio: no elige ni cambia parámetros.'],
  },
  {
    type: 'market',
    instrument_id: 'US500',
    from: '2023-11-02T00:00:00Z',
    to: '2025-11-01T00:00:00Z',
    holdout_start: '2025-11-01T00:00:00Z',
    suspicious_candles: 0,
    rolls: 8,
  },
  {
    type: 'market_error',
    instrument_id: 'US100',
    message: 'sin velas de futuros guardadas de US100',
  },
  {
    type: 'curve',
    instrument_id: 'US500',
    variant: 0,
    points: [{ at: '2023-11-02T21:00:00Z', equity: '10000' }],
  },
  {
    type: 'curve',
    instrument_id: 'US500',
    variant: 0,
    points: [{ at: '2025-10-31T21:00:00Z', equity: '10200' }],
  },
  { type: 'variant', instrument_id: 'US500', variant: 0, metrics: metrics('0.02') },
  {
    type: 'curve',
    instrument_id: 'US500',
    variant: 1,
    points: [
      { at: '2023-11-02T21:00:00Z', equity: '10000' },
      { at: '2025-10-31T21:00:00Z', equity: '10500' },
    ],
  },
  { type: 'variant', instrument_id: 'US500', variant: 1, metrics: metrics('0.05') },
  {
    type: 'done',
    summary: {
      n_planned: 4,
      n_tried: 2,
      dsr_trials: 365,
      best: {
        instrument_id: 'US500',
        variant: 1,
        total_return: '0.05',
        dsr: 0.03,
        label: 'mejor de 2 variantes en muestra — sesgo de selección, no es una predicción',
      },
      ranking: [
        { instrument_id: 'US500', variant: 1, rank: 1 },
        { instrument_id: 'US500', variant: 0, rank: 2 },
      ],
      returns: { min: '0.02', median: '0.035', max: '0.05' },
      selection_bias_label:
        'mejor de 2 variantes en muestra — sesgo de selección, no es una predicción',
      registry_row: 'R???,2026-12-01,descriptivo (barrido de variantes),x',
    },
  },
]

const sse = (ms: SweepMessage[]) => ms.map((m) => `data: ${JSON.stringify(m)}\n\n`).join('')

const DETAIL: SweepDetail = {
  instrument_id: 'US500',
  variant: VARIANTS[1],
  from: '2023-11-02T00:00:00Z',
  to: '2025-11-01T00:00:00Z',
  holdout_start: '2025-11-01T00:00:00Z',
  account_currency: 'EUR',
  initial_equity: '10000',
  dsr_trials: 365,
  metrics: metrics('0.05'),
  equity: [
    { at: '2023-11-02T21:00:00Z', equity: '10000', drawdown: '0' },
    { at: '2025-10-31T21:00:00Z', equity: '10500', drawdown: '0.01' },
  ],
  trades: [
    {
      id: 0,
      side: 'long',
      entry_at: '2024-01-22T15:00:00Z',
      closed_at: '2024-01-22T16:00:00Z',
      entry_price: '4801.5',
      exit_reason: 'tp1',
      net_pnl_account: '25.40',
      r_multiple: '1.2',
      costs: { spread_slippage: '1.10', commission: '0', funding: '0.20', total: '1.30' },
    },
  ],
  costs: { spread_slippage: '1.10', commission: '0', funding: '0.20', total: '1.30' },
  rejected: { StopTooFar: 3 },
  selection_bias_label:
    'mejor de 4 variantes en muestra — sesgo de selección, no es una predicción',
  notes: ['Exploratorio.'],
}

function gateway() {
  const calls: { url: string; body: unknown }[] = []
  vi.stubGlobal(
    'fetch',
    vi.fn(async (url: string, init?: RequestInit) => {
      calls.push({ url, body: init?.body ? JSON.parse(String(init.body)) : null })
      if (url === '/api/v1/backtest/sweep/options') return Response.json(OPTIONS)
      if (url === '/api/v1/backtest/sweep')
        return new Response(sse(MESSAGES), { headers: { 'content-type': 'text/event-stream' } })
      if (url === '/api/v1/backtest/sweep/variant') return Response.json(DETAIL)
      return new Response('', { status: 503 })
    }),
  )
  return calls
}

afterEach(() => {
  vi.unstubAllGlobals()
})

describe('los mensajes del barrido (#1028)', () => {
  it('lee los bloques SSE y junta los trozos de cada curva', () => {
    const parsed = parseSse(sse(MESSAGES.slice(0, 3)))
    expect(parsed.map((m) => m.type)).toEqual(['start', 'market', 'market_error'])
    const s = MESSAGES.reduce(applySweep, EMPTY_SWEEP)
    expect(s.curves[runKey('US500', 0)].map((p) => p.equity)).toEqual(['10000', '10200'])
    expect(s.order).toEqual(['US500#0', 'US500#1'])
    expect(s.marketErrors.US100).toContain('sin velas')
    expect(ranks(s)).toEqual({ 'US500#1': 1, 'US500#0': 2 })
    // un start nuevo empieza de cero
    expect(applySweep(s, MESSAGES[0]).order).toEqual([])
  })

  it('escalas: marcas redondas, inicios de mes y opacidad por puesto', () => {
    expect(niceTicks(9800, 10600, 4)).toEqual([9800, 10000, 10200, 10400, 10600])
    const ticks = monthTicks(Date.UTC(2023, 10, 2), Date.UTC(2025, 10, 1), 6)
    expect(ticks.length).toBeGreaterThan(2)
    expect(ticks.every((t) => new Date(t).getUTCDate() === 1)).toBe(true)
    expect(rankAlpha(1, 10)).toBeGreaterThan(rankAlpha(10, 10))
    expect(rankAlpha(undefined, 10)).toBe(0.5)
  })
})

describe('el panel del barrido (#1028)', () => {
  it('cargar la estrategia arranca el barrido: sin play, con la etiqueta de sesgo de selección', async () => {
    const calls = gateway()
    render(<BacktestSweepPanel />)
    const select = await screen.findByRole('combobox', { name: 'Estrategia' })
    expect(calls.some((c) => c.url === '/api/v1/backtest/sweep')).toBe(false)
    await act(async () => {
      fireEvent.change(select, { target: { value: 'engine' } })
    })
    expect(await screen.findByText(/sesgo de selección, no es una predicción/)).toBeVisible()
    const post = calls.find((c) => c.url === '/api/v1/backtest/sweep')
    expect(post?.body).toEqual({
      strategy: { kind: 'engine', id: 'confluence' },
      markets: ['US500', 'US100'],
      initial_equity: '10000',
    })
    // nada que reproducir
    expect(screen.queryByRole('button', { name: /reproducir|play|pausa/i })).toBeNull()
    expect(screen.getByRole('img', { name: /Curvas de capital de 2 corridas/ })).toBeInTheDocument()
    expect(document.body).toHaveTextContent('2 corridas terminadas de 4')
    expect(document.body).toHaveTextContent('US100: sin velas de futuros guardadas de US100')
    expect(document.body).toHaveTextContent('N = 365')
    // la tabla en el orden del motor: la mejor primero
    const rows = screen.getAllByRole('row').slice(1)
    expect(rows[0]).toHaveTextContent('score.min_score 6')
    expect(rows[0]).toHaveTextContent('+5,0 %')
  })

  it('tocar una corrida abre su detalle con parámetros, costos y operaciones', async () => {
    const calls = gateway()
    render(<BacktestSweepPanel />)
    const select = await screen.findByRole('combobox', { name: 'Estrategia' })
    await act(async () => {
      fireEvent.change(select, { target: { value: 'engine' } })
    })
    await screen.findByText(/sesgo de selección, no es una predicción/)
    fireEvent.click(screen.getByRole('button', { name: /US500 · score.min_score 6/ }))
    const detail = await screen.findByRole('region', { name: 'Detalle de la corrida' })
    expect(await within(detail).findByText('Parámetros frente a la base')).toBeVisible()
    expect(detail).toHaveTextContent('→ 6')
    expect(detail).toHaveTextContent('Financiación (swap)')
    expect(detail).toHaveTextContent('TP1')
    expect(detail).toHaveTextContent('StopTooFar 3')
    expect(detail).toHaveTextContent('mejor de 4 variantes en muestra')
    const req = calls.find((c) => c.url === '/api/v1/backtest/sweep/variant')
    expect(req?.body).toMatchObject({ instrument_id: 'US500', variant: 1 })
    fireEvent.click(within(detail).getByRole('button', { name: 'Cerrar' }))
    expect(screen.queryByRole('region', { name: 'Detalle de la corrida' })).toBeNull()
  })

  it('la estrategia que mandó el Laboratorio arranca sola', async () => {
    const calls = gateway()
    const spec = { entry: [{ type: 'ma_cross', params: {} }] } as unknown as StrategySpec
    sendSpecToReplay(spec)
    render(<BacktestSweepPanel />)
    await screen.findByText(/sesgo de selección, no es una predicción/)
    const post = calls.find((c) => c.url === '/api/v1/backtest/sweep')
    expect(post?.body).toMatchObject({ strategy: { kind: 'lab' } })
  })
})
