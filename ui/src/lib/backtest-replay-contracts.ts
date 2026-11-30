/**
 * Tipos de `contracts/backtest_replay.v1.schema.json` (#965) para la UI: las opciones del
 * formulario, el pedido y la línea de tiempo que manda el motor. Son la misma forma del contrato.
 * Precios y montos como texto decimal; índices relativos a `candles` (0 = primera vela del tramo).
 */
import type { StrategySpec } from '@/lib/lab-contracts'

type Decimal = string
type Utc = string
export type ReplayTimeframe = '15m' | '1h'

/** `backtest_replay.v1#/$defs/options` (`GET /api/v1/backtest/replay/options`). */
export type ReplayOptions = {
  max_days: number
  warmup_days: number
  source_label: string
  strategies: { kind: 'engine'; id: 'confluence'; label: string; timeframes: ReplayTimeframe[] }[]
  instruments: { instrument_id: string; first_candle: Utc; holdout_start: Utc }[]
}

export type ReplayStrategyChoice =
  { kind: 'engine'; id: 'confluence' } | { kind: 'lab'; spec: StrategySpec }

/** `backtest_replay.v1#/$defs/request` (`POST /api/v1/backtest/replay`). */
export type ReplayRequest = {
  strategy: ReplayStrategyChoice
  instrument_id: string
  timeframe: ReplayTimeframe
  from: Utc
  to: Utc
  initial_equity: Decimal
}

export type ExitReason =
  | 'stop'
  | 'stop_gap'
  | 'tp1'
  | 'break_even'
  | 'trailing'
  | 'time'
  | 'forced'
  | 'planned'
  | 'target'
  | 'end_of_data'

export type ReplayCandle = {
  start: Utc
  open: Decimal
  high: Decimal
  low: Decimal
  close: Decimal
}

export type ReplayTrade = {
  id: number
  side: 'long' | 'short'
  signal_index: number
  signal_at: Utc
  entry_index: number
  entry_at: Utc
  close_index: number
  closed_at: Utc
  open_at_end: boolean
  reference: Decimal
  entry_mid: Decimal
  entry_price: Decimal
  size: Decimal
  stops: { index: number; price: Decimal }[]
  target: Decimal | null
  exits: {
    index: number
    at: Utc
    mid: Decimal
    price: Decimal
    fraction: Decimal
    reason: ExitReason
  }[]
  costs: { spread_slippage: Decimal; commission: Decimal; funding: Decimal; total: Decimal }
  gross_pnl: Decimal
  net_pnl: Decimal
  net_pnl_account: Decimal
  r_multiple: Decimal | null
}

export type ReplayEvent = {
  index: number
  at: Utc
  kind: 'signal' | 'entry' | 'stop' | 'target' | 'exit'
  trade: number
  side: 'long' | 'short'
  price: Decimal
  reason?: ExitReason
}

/** `backtest_replay.v1`. */
export type BacktestReplay = {
  strategy: {
    kind: 'engine' | 'lab'
    id: 'confluence' | null
    label: string
    spec_sha256: string | null
    cost_multiplier: Decimal | null
  }
  instrument_id: string
  candle_source: 'futures'
  source_label: string
  timeframe: ReplayTimeframe
  execution_timeframe: '15m'
  from: Utc
  to: Utc
  warmup_from: Utc
  holdout_start: Utc
  initial_equity: Decimal
  account_currency: string
  candles: ReplayCandle[]
  lines: { id: string; label: string; values: (Decimal | null)[] }[]
  bands: { id: string; label: string; values: ('up' | 'down' | 'neutral' | null)[] }[]
  trades: ReplayTrade[]
  events: ReplayEvent[]
  equity: Decimal[]
  final_equity: Decimal
  rejected: Record<string, number>
  suspicious_candles: number
  rolls: number
  notes: string[]
}
