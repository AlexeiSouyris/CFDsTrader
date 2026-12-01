/**
 * Lectura de los estudios descriptivos desde el gateway (#1031), solo `GET`:
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `GET /api/v1/analytics/seasonality` | `gateway_seasonality.v1` (#1037) |
 *
 * Son estudios del pasado que cambian poco: se piden cada 10 minutos.
 */
import type { GatewaySeasonality } from '@/lib/analytics-contracts'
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
