/**
 * Tipos de `contracts/backtest_sweep.v1.schema.json` (#1028): el barrido de variantes. Cada
 * mensaje del SSE es un `SweepMessage`. Montos como texto decimal; `total_return`,
 * `max_drawdown` y `win_rate` como fracción. Lo calcula todo el motor.
 */
import type { ExitReason, ReplayStrategyChoice } from '@/lib/backtest-replay-contracts'

type Decimal = string
type Utc = string

/** `$defs/request` (`POST /api/v1/backtest/sweep`). */
export type SweepRequest = {
  strategy: ReplayStrategyChoice
  markets?: string[]
  initial_equity: Decimal
}

/** `$defs/detail_request` (`POST /api/v1/backtest/sweep/variant`). */
export type SweepDetailRequest = SweepRequest & { instrument_id: string; variant: number }

/** `$defs/options` (`GET /api/v1/backtest/sweep/options`). */
export type SweepOptions = {
  period_days: number
  max_markets: number
  default_markets: string[]
  max_variants: number
  source_label: string
  instruments: { instrument_id: string; first_candle: Utc; holdout_start: Utc }[]
}

export type VariantParam = { key: string; base: string; value: string }

export type VariantDef = { id: number; label: string; base: boolean; params: VariantParam[] }

export type SweepMetrics = {
  trades: number
  final_equity: Decimal
  total_return: Decimal
  max_drawdown: Decimal
  win_rate: Decimal | null
  profit_factor: Decimal | null
  months: number
  sharpe_monthly: number | null
  dsr: number | null
  rejected: number
}

export type CurvePoint = { at: Utc; equity: Decimal }

export type SweepSummary = {
  n_planned: number
  n_tried: number
  dsr_trials: number
  best: {
    instrument_id: string
    variant: number
    total_return: Decimal
    dsr: number | null
    label: string
  } | null
  ranking: { instrument_id: string; variant: number; rank: number }[]
  returns: { min: Decimal; median: Decimal; max: Decimal } | null
  selection_bias_label: string
  registry_row: string
}

export type SweepMessage =
  | {
      type: 'start'
      strategy: { kind: 'engine' | 'lab'; label: string }
      account_currency: string
      initial_equity: Decimal
      markets: string[]
      variants: VariantDef[]
      n_planned: number
      dsr_trials: number
      notes: string[]
    }
  | {
      type: 'market'
      instrument_id: string
      from: Utc
      to: Utc
      holdout_start: Utc
      suspicious_candles: number
      rolls: number
    }
  | { type: 'market_error'; instrument_id: string; message: string }
  | { type: 'curve'; instrument_id: string; variant: number; points: CurvePoint[] }
  | { type: 'variant'; instrument_id: string; variant: number; metrics: SweepMetrics }
  | { type: 'variant_skipped'; instrument_id: string; variant: number; reason: string }
  | { type: 'done'; summary: SweepSummary }
  | { type: 'error'; message: string }

export type SweepCosts = {
  spread_slippage: Decimal
  commission: Decimal
  funding: Decimal
  total: Decimal
}

/** `$defs/detail`. */
export type SweepDetail = {
  instrument_id: string
  variant: VariantDef
  from: Utc
  to: Utc
  holdout_start: Utc
  account_currency: string
  initial_equity: Decimal
  dsr_trials: number
  metrics: SweepMetrics
  equity: { at: Utc; equity: Decimal; drawdown: Decimal }[]
  trades: {
    id: number
    side: 'long' | 'short'
    entry_at: Utc
    closed_at: Utc
    entry_price: Decimal
    exit_reason: ExitReason
    net_pnl_account: Decimal
    r_multiple: Decimal | null
    costs: SweepCosts
  }[]
  costs: SweepCosts
  rejected: Record<string, number>
  selection_bias_label: string
  notes: string[]
}
