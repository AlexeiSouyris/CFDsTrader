/**
 * Probabilidades de mercados de predicción desde el gateway (#1131, ADR 0028), solo `GET`:
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `GET /api/v1/prediction-markets` | `gateway_prediction_markets.v1` |
 *
 * Tipos que siguen **exactamente** el contrato. La probabilidad implícita, los rangos de la Fed y
 * la curva del Tesoro los arma el motor; la UI solo los muestra. Informativo, no asesoramiento.
 */
import { REFRESH_MS, useRemote } from '@/lib/liquidity-api'

export type PriceMethod = 'mid' | 'last' | 'none'

export interface FedStrike {
  market_id: string
  floor_strike: string
  yes_bid: string | null
  yes_ask: string | null
  last_price: string | null
  probability_above: string | null
  method: PriceMethod
}

export interface FedBucket {
  low: string | null
  high: string | null
  probability: string
}

export interface FedMeeting {
  venue: 'kalshi'
  tag: string
  event_id: string
  event_title: string
  close_time: string
  retrieved_at: string
  strikes: FedStrike[]
  monotone: boolean
  buckets: FedBucket[]
}

export interface TreasuryYield {
  tenor: string
  ref_date: string
  yield_pct: string
  published_at: string
}

export interface PredictionMarket {
  market_id: string
  question: string
  label: string | null
  probability: string | null
  method: PriceMethod
  close_time: string | null
  volume: string | null
}

export interface PredictionEvent {
  venue: 'kalshi' | 'polymarket'
  tag: string
  event_id: string
  event_title: string
  retrieved_at: string
  markets: PredictionMarket[]
}

/** `gateway_prediction_markets.v1`: respuesta de `GET /api/v1/prediction-markets`. */
export interface GatewayPredictionMarkets {
  as_of: string
  disclaimer: string
  max_age_hours: number
  max_spread: string
  fed: FedMeeting | null
  treasury: TreasuryYield[]
  events: PredictionEvent[]
}

export async function fetchPredictionMarkets(
  signal?: AbortSignal,
): Promise<GatewayPredictionMarkets> {
  const res = await fetch('/api/v1/prediction-markets', {
    signal,
    headers: { Accept: 'application/json' },
  })
  if (!res.ok) throw new Error(`el gateway respondió ${res.status}`)
  const body = (await res.json()) as Partial<GatewayPredictionMarkets> | null
  if (!body || !Array.isArray(body.events) || typeof body.disclaimer !== 'string') {
    throw new Error('el gateway respondió algo que no es gateway_prediction_markets.v1')
  }
  return body as GatewayPredictionMarkets
}

export const usePredictionMarkets = () =>
  useRemote('prediction-markets', fetchPredictionMarkets, REFRESH_MS)
