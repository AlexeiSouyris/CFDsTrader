/**
 * Buques tanque con carga estimada desde el gateway (#1049), solo `GET`:
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `GET /api/v1/tankers` | `gateway_tankers.v1` |
 */
import { REFRESH_MS, useRemote } from '@/lib/liquidity-api'
import type { GatewayTankers } from '@/lib/tankers-contracts'

export async function fetchTankers(signal?: AbortSignal): Promise<GatewayTankers> {
  const res = await fetch('/api/v1/tankers', { signal, headers: { Accept: 'application/json' } })
  if (!res.ok) throw new Error(`el gateway respondió ${res.status}`)
  const body = (await res.json()) as Partial<GatewayTankers> | null
  if (!body || !Array.isArray(body.vessels) || !body.summary) {
    throw new Error('el gateway respondió algo que no es gateway_tankers.v1')
  }
  return body as GatewayTankers
}

export const useTankers = () => useRemote('tankers', fetchTankers, REFRESH_MS)
