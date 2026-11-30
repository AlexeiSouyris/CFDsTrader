/**
 * Backtest visual (#965): el reproductor recorta la línea de tiempo del motor a la vela del cursor
 * (nunca una posterior), los controles (vela a vela, de operación en operación, reproducir y
 * pausar, velocidad) y el modo paso a paso con movimiento reducido. La UI no calcula nada: todo
 * lo que muestra viene en `backtest_replay.v1`.
 */
import { act, fireEvent, render, screen, within } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { frame, nextTrade, prevTrade } from '@/lib/backtest-player'
import { sendSpecToReplay } from '@/lib/backtest-replay-api'
import type { BacktestReplay, ReplayOptions } from '@/lib/backtest-replay-contracts'
import type { StrategySpec } from '@/lib/lab-contracts'
import { BacktestReplayPanel } from '@/views/backtest-replay'

const candle = (i: number, close: string) => ({
  start: `2024-01-22T${String(14 + Math.floor((30 + 15 * i) / 60)).padStart(2, '0')}:${String((30 + 15 * i) % 60).padStart(2, '0')}:00Z`,
  open: '4800',
  high: '4810',
  low: '4790',
  close,
})

/** Seis velas; una operación larga: señal en 1, entra en 2, el stop sube en 4, sale en 5. */
const REPLAY: BacktestReplay = {
  strategy: {
    kind: 'engine',
    id: 'confluence',
    label: 'Confluencia del motor (spec §6)',
    spec_sha256: null,
    cost_multiplier: null,
  },
  instrument_id: 'US500',
  candle_source: 'futures',
  source_label: 'futuros CME/Eurex',
  timeframe: '15m',
  execution_timeframe: '15m',
  from: '2024-01-22T00:00:00Z',
  to: '2024-01-23T00:00:00Z',
  warmup_from: '2023-12-23T00:00:00Z',
  holdout_start: '2025-11-01T00:00:00Z',
  initial_equity: '10000',
  account_currency: 'EUR',
  candles: ['4801.25', '4802', '4803', '4804', '4805', '4806'].map((c, i) => candle(i, c)),
  lines: [
    { id: 'sma', label: 'SMA 50 (15m)', values: [null, '4800', '4801', '4802', '4803', '4804'] },
  ],
  bands: [
    { id: 'trend_1h', label: 'Tendencia de 1h', values: [null, 'up', 'up', 'up', 'up', 'up'] },
  ],
  trades: [
    {
      id: 0,
      side: 'long',
      signal_index: 1,
      signal_at: '2024-01-22T15:00:00Z',
      entry_index: 2,
      entry_at: '2024-01-22T15:00:00Z',
      close_index: 5,
      closed_at: '2024-01-22T16:00:00Z',
      open_at_end: false,
      reference: '4802',
      entry_mid: '4803',
      entry_price: '4803.5',
      size: '2',
      stops: [
        { index: 2, price: '4795' },
        { index: 4, price: '4803.5' },
      ],
      target: '4820',
      exits: [
        {
          index: 5,
          at: '2024-01-22T16:00:00Z',
          mid: '4803.5',
          price: '4803',
          fraction: '1',
          reason: 'break_even',
        },
      ],
      costs: { spread_slippage: '2', commission: '0', funding: '0', total: '2' },
      gross_pnl: '-1',
      net_pnl: '-1',
      net_pnl_account: '-1',
      r_multiple: '-0.06',
    },
  ],
  events: [
    { index: 1, at: '2024-01-22T15:00:00Z', kind: 'signal', trade: 0, side: 'long', price: '4802' },
    {
      index: 2,
      at: '2024-01-22T15:00:00Z',
      kind: 'entry',
      trade: 0,
      side: 'long',
      price: '4803.5',
    },
    { index: 2, at: '2024-01-22T15:00:00Z', kind: 'stop', trade: 0, side: 'long', price: '4795' },
    { index: 2, at: '2024-01-22T15:00:00Z', kind: 'target', trade: 0, side: 'long', price: '4820' },
    { index: 4, at: '2024-01-22T15:30:00Z', kind: 'stop', trade: 0, side: 'long', price: '4803.5' },
    {
      index: 5,
      at: '2024-01-22T16:00:00Z',
      kind: 'exit',
      trade: 0,
      side: 'long',
      price: '4803',
      reason: 'break_even',
    },
  ],
  equity: ['10000', '10000', '10000', '10000', '10000', '9999'],
  final_equity: '9999',
  rejected: { StopTooFar: 3 },
  suspicious_candles: 0,
  rolls: 0,
  notes: ['Mirar no es medir: esta reproducción no se guarda ni cuenta como ensayo.'],
}

const OPTIONS: ReplayOptions = {
  max_days: 92,
  warmup_days: 30,
  source_label: 'futuros CME/Eurex',
  strategies: [
    {
      kind: 'engine',
      id: 'confluence',
      label: 'Confluencia del motor (spec §6)',
      timeframes: ['15m'],
    },
  ],
  instruments: [
    {
      instrument_id: 'US500',
      first_candle: '2011-01-02T23:00:00Z',
      holdout_start: '2025-11-01T00:00:00Z',
    },
  ],
}

afterEach(() => {
  vi.unstubAllGlobals()
  vi.useRealTimers()
})

describe('frame: lo que se ve en el cursor (#965)', () => {
  it('nunca incluye una vela, un valor ni un evento posterior al cursor', () => {
    for (let k = 0; k < REPLAY.candles.length; k++) {
      const f = frame(REPLAY, k)
      expect(f.candles).toHaveLength(k + 1)
      expect(f.lines[0].values).toHaveLength(k + 1)
      expect(f.bands[0].values).toHaveLength(k + 1)
      expect(f.equity).toHaveLength(k + 1)
      expect(f.events.every((e) => e.index <= k)).toBe(true)
    }
    // fuera de rango, el cursor queda en los bordes
    expect(frame(REPLAY, 99).cursor).toBe(5)
    expect(frame(REPLAY, -3).cursor).toBe(0)
  })

  it('la operación está abierta desde la entrada hasta su salida, con el stop vigente', () => {
    expect(frame(REPLAY, 1).open).toBeNull()
    expect(frame(REPLAY, 2).open?.stop).toBe('4795')
    expect(frame(REPLAY, 3).open?.stop).toBe('4795')
    expect(frame(REPLAY, 4).open?.stop).toBe('4803.5')
    const end = frame(REPLAY, 5)
    expect(end.open).toBeNull()
    expect(end.closed.map((t) => t.id)).toEqual([0])
    expect(frame(REPLAY, 4).closed).toEqual([])
  })

  it('salta a la señal de la operación siguiente o anterior', () => {
    expect(nextTrade(REPLAY.trades, 0)).toBe(1)
    expect(nextTrade(REPLAY.trades, 1)).toBeNull()
    expect(prevTrade(REPLAY.trades, 5)).toBe(1)
    expect(prevTrade(REPLAY.trades, 1)).toBeNull()
  })
})

function gateway(replay: BacktestReplay = REPLAY) {
  const calls: { url: string; body: unknown }[] = []
  vi.stubGlobal(
    'fetch',
    vi.fn(async (url: string, init?: RequestInit) => {
      calls.push({ url, body: init?.body ? JSON.parse(String(init.body)) : null })
      if (url === '/api/v1/backtest/replay/options') return Response.json(OPTIONS)
      if (url === '/api/v1/backtest/replay') return Response.json(replay)
      return new Response('', { status: 503 })
    }),
  )
  return calls
}

const caption = () => screen.getByRole('slider').closest('label')?.textContent ?? ''

async function started() {
  render(<BacktestReplayPanel />)
  fireEvent.click(await screen.findByRole('button', { name: 'Correr el backtest' }))
  return screen.findByRole('region', { name: 'Reproducción del backtest' })
}

describe('el panel del backtest visual (#965)', () => {
  it('pide el tramo del período de investigación y empieza en la primera vela', async () => {
    const calls = gateway()
    await started()
    const post = calls.find((c) => c.url === '/api/v1/backtest/replay')
    expect(post?.body).toEqual({
      strategy: { kind: 'engine', id: 'confluence' },
      instrument_id: 'US500',
      timeframe: '15m',
      from: '2025-10-02T00:00:00Z',
      to: '2025-11-01T00:00:00Z',
      initial_equity: '10000',
    })
    expect(caption()).toContain('Vela 1 de 6')
    expect(screen.getByText('Todavía no hubo operaciones.')).toBeVisible()
    // las señales no operadas se muestran recién al final
    expect(document.body).not.toHaveTextContent('StopTooFar')
  })

  it('avanza vela a vela y de operación en operación, sin mostrar nada posterior', async () => {
    gateway()
    await started()
    const bar = screen.getByRole('toolbar', { name: 'Controles de la reproducción' })
    fireEvent.click(within(bar).getByRole('button', { name: 'Operación siguiente ⏭' }))
    expect(caption()).toContain('Vela 2 de 6')
    expect(screen.getByText(/Señal en esta vela/)).toBeVisible()
    fireEvent.click(within(bar).getByRole('button', { name: 'Vela ▶' }))
    const table = screen.getByRole('table', { name: 'Operaciones de la reproducción' })
    expect(table).toHaveTextContent('abierta')
    // el stop y el objetivo de la operación abierta, tal como los puso el motor
    expect(document.body).toHaveTextContent('stop 4.795,00')
    expect(document.body).toHaveTextContent('objetivo 4.820,00')
    fireEvent.click(within(bar).getByRole('button', { name: 'Vela ▶' }))
    fireEvent.click(within(bar).getByRole('button', { name: 'Vela ▶' }))
    expect(document.body).toHaveTextContent('stop 4.803,50')
    fireEvent.click(within(bar).getByRole('button', { name: 'Vela ▶' }))
    expect(table).toHaveTextContent('stop en la entrada')
    expect(table).toHaveTextContent('−1')
    expect(document.body).toHaveTextContent('Capital realizado: 9.999,00 EUR')
    expect(document.body).toHaveTextContent('StopTooFar 3')
    fireEvent.click(within(bar).getByRole('button', { name: '⏮ Operación anterior' }))
    expect(caption()).toContain('Vela 2 de 6')
    // las flechas del teclado también mueven de a una vela
    fireEvent.keyDown(screen.getByRole('region', { name: 'Reproducción del backtest' }), {
      key: 'ArrowRight',
    })
    expect(caption()).toContain('Vela 3 de 6')
  })

  it('reproduce a la velocidad elegida y se pausa', async () => {
    gateway()
    await started()
    vi.useFakeTimers()
    const bar = screen.getByRole('toolbar', { name: 'Controles de la reproducción' })
    fireEvent.click(within(bar).getByRole('button', { name: '2 velas/s' }))
    fireEvent.click(within(bar).getByRole('button', { name: 'Reproducir' }))
    act(() => vi.advanceTimersByTime(1000))
    expect(caption()).toContain('Vela 3 de 6')
    fireEvent.click(within(bar).getByRole('button', { name: 'Pausa' }))
    act(() => vi.advanceTimersByTime(5000))
    expect(caption()).toContain('Vela 3 de 6')
  })

  it('con movimiento reducido no hay reproducción automática: paso a paso', async () => {
    vi.stubGlobal('matchMedia', (query: string) => ({
      matches: query.includes('prefers-reduced-motion'),
      media: query,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    }))
    gateway()
    await started()
    const bar = screen.getByRole('toolbar', { name: 'Controles de la reproducción' })
    expect(within(bar).queryByRole('button', { name: 'Reproducir' })).toBeNull()
    expect(screen.getByText(/Movimiento reducido/)).toBeVisible()
    fireEvent.click(within(bar).getByRole('button', { name: 'Vela ▶' }))
    expect(caption()).toContain('Vela 2 de 6')
  })

  it('una estrategia mandada desde el Laboratorio va como spec, con su instrumento y timeframe', async () => {
    const spec = {
      catalog_version: 1,
      market: { instrument_id: 'US500', source: 'futures', timeframe: '1h' },
      direction: 'both',
      entry: [{ type: 'ma_cross', params: { average: 'ema', fast: 5, slow: 20 } }],
      filters: [],
      stop: { type: 'atr', params: { period: 14, k: '1.5' } },
      exit: { type: 'time_target', params: { max_candles: 8 } },
      risk_pct: '0.5',
      cost_multiplier: '1',
      period: { from: '2020-01-01T00:00:00Z', to: '2020-02-01T00:00:00Z' },
      mode: 'exploratory',
    } as unknown as StrategySpec
    sendSpecToReplay(spec)
    const calls = gateway()
    await started()
    const post = calls.find((c) => c.url === '/api/v1/backtest/replay')?.body as {
      strategy: unknown
      timeframe: string
    }
    expect(post.strategy).toEqual({ kind: 'lab', spec })
    expect(post.timeframe).toBe('1h')
  })

  it('muestra el rechazo del motor tal cual', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async (url: string) =>
        url.endsWith('/options')
          ? Response.json(OPTIONS)
          : new Response('el tramo toca el fuera de muestra', { status: 422 }),
      ),
    )
    render(<BacktestReplayPanel />)
    fireEvent.click(await screen.findByRole('button', { name: 'Correr el backtest' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('el tramo toca el fuera de muestra')
  })
})
