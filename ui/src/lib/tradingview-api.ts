/**
 * Alertas de TradingView recibidas por el webhook del gateway (#944), solo `GET`:
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `GET /api/v1/tradingview/alerts` | `tradingview_alert.v1[]`, la más nueva primero |
 *
 * SOLO INFORMATIVAS: el motor no las usa para decidir ni para enviar órdenes. La UI las muestra
 * tal cual, sin cálculos.
 */
import { REFRESH_MS, useRemote } from '@/lib/liquidity-api'

/** `contracts/tradingview_alert.v1`. */
export type TradingViewAlert = {
  seq: number
  received_at: string
  ticker: string | null
  exchange: string | null
  interval: string | null
  price: string | null
  alert_time: string | null
  message: string
}

export async function fetchTradingViewAlerts(signal?: AbortSignal): Promise<TradingViewAlert[]> {
  const res = await fetch('/api/v1/tradingview/alerts', {
    signal,
    headers: { Accept: 'application/json' },
  })
  if (!res.ok) throw new Error(`el gateway respondió ${res.status}`)
  return (await res.json()) as TradingViewAlert[]
}

export const useTradingViewAlerts = () =>
  useRemote('tradingview-alerts', fetchTradingViewAlerts, REFRESH_MS)
