/**
 * Lección 2.1 (#925): una vela real de 15 minutos con el spread típico del CFD al lado. La vela la
 * sortea el motor (solo del período de investigación) y él calcula el rango, el spread como % del
 * rango y el spread en R.
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `POST /api/v1/academy/widgets/candle_spread` | `academy_candle_spread.v1#/$defs/request` → `academy_candle_spread.v1` |
 */
import { request } from '@/lib/paper-api'

/** `academy_candle_spread.v1#/$defs/request`. */
export type CandleSpreadRequest = {
  instrument_id?: string | null
  seed?: string | null
  stop_points?: string | null
}

/** `academy_candle_spread.v1`. */
export type CandleSpread = {
  instrument_id: string
  instruments: string[]
  seed: string
  timeframe: '15m'
  candle: { start: string; open: string; high: string; low: string; close: string }
  spread_points: string
  range_points: string
  spread_pct_of_range: string | null
  stop_points: string | null
  spread_r: string | null
}

export const fetchCandleSpread = (req: CandleSpreadRequest, signal?: AbortSignal) =>
  request<CandleSpread>('/api/v1/academy/widgets/candle_spread', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(req),
    signal,
  })
