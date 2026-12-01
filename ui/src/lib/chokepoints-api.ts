/**
 * Lectura de los pasos estrechos de energía desde el gateway (ADR 0022, #999), solo `GET`:
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `GET /api/v1/chokepoints` | `gateway_chokepoints.v1` |
 *
 * Los buques salen de `lib/ais-api.ts` (#1035).
 */
import type { GatewayChokepoints } from '@/lib/chokepoints-contracts'
import { REFRESH_MS, useRemote } from '@/lib/liquidity-api'

export async function fetchChokepoints(signal?: AbortSignal): Promise<GatewayChokepoints> {
  const res = await fetch('/api/v1/chokepoints', {
    signal,
    headers: { Accept: 'application/json' },
  })
  if (!res.ok) throw new Error(`el gateway respondió ${res.status}`)
  const body = (await res.json()) as Partial<GatewayChokepoints> | null
  if (!body || !Array.isArray(body.chokepoints) || !body.sources) {
    throw new Error('el gateway respondió algo que no es gateway_chokepoints.v1')
  }
  return body as GatewayChokepoints
}

export const useChokepoints = () => useRemote('chokepoints', fetchChokepoints, REFRESH_MS)
