/**
 * Lección 2.3 (#925): las velas de alrededor de una publicación oficial y, para cada vela `t`, la
 * ejecución en la apertura de `t+1` con medio spread y slippage. Todo lo calcula el motor.
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `POST /api/v1/academy/widgets/news_fill` | `academy_news_fill.v1#/$defs/request` → `academy_news_fill.v1` |
 */
import { request } from '@/lib/paper-api'

export type NewsFillRequest = { instrument_id?: string | null; seed?: string | null }

export type NewsExecution = {
  decision_close: string
  next_open: string
  /** apertura de t+1 − cierre de t, con signo */
  moved_points: string
  fill_long: string
  fill_short: string
}

/** `academy_news_fill.v1`. */
export type NewsFill = {
  instrument_id: string
  instruments: string[]
  seed: string
  timeframe: '15m'
  release: { series: 'fomc_statement' | 'cpi' | 'employment_situation'; published_at: string }
  release_index: number
  bars: { start: string; open: string; high: string; low: string; close: string }[]
  /** una por vela; la última es null */
  executions: (NewsExecution | null)[]
  spread_points: string
  adverse_points: string
}

export const fetchNewsFill = (req: NewsFillRequest, signal?: AbortSignal) =>
  request<NewsFill>('/api/v1/academy/widgets/news_fill', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(req),
    signal,
  })
