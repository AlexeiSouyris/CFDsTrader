/**
 * Lectura de los estudios descriptivos desde el gateway (#1031), solo `GET`:
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `GET /api/v1/analytics/seasonality` | `gateway_seasonality.v1` (#1037) |
 * | `GET /api/v1/analytics/event-study` | `gateway_event_study.v1` (#1038) |
 * | `GET /api/v1/analytics/correlation` | `gateway_correlation.v1` (#1039) |
 *
 * Son estudios del pasado que cambian poco: se piden cada 10 minutos.
 */
import type {
  GatewayCorrelation,
  GatewayEventStudy,
  GatewaySeasonality,
} from '@/lib/analytics-contracts'
import { useRemote } from '@/lib/liquidity-api'

const EVERY_MS = 600_000

async function getJson<T>(url: string, signal?: AbortSignal): Promise<T> {
  const res = await fetch(url, { signal, headers: { Accept: 'application/json' } })
  if (!res.ok) throw new Error(`el gateway respondió ${res.status}`)
  return (await res.json()) as T
}

export const fetchSeasonality = (signal?: AbortSignal) =>
  getJson<GatewaySeasonality>('/api/v1/analytics/seasonality', signal)

export const useSeasonality = () => useRemote('analytics-seasonality', fetchSeasonality, EVERY_MS)

export const fetchEventStudy = (signal?: AbortSignal) =>
  getJson<GatewayEventStudy>('/api/v1/analytics/event-study', signal)

export const useEventStudy = () => useRemote('analytics-event-study', fetchEventStudy, EVERY_MS)

export const fetchCorrelation = (signal?: AbortSignal) =>
  getJson<GatewayCorrelation>('/api/v1/analytics/correlation', signal)

export const useCorrelation = () => useRemote('analytics-correlation', fetchCorrelation, EVERY_MS)
