/**
 * Lectura de los pasos estrechos de energía desde el gateway (ADR 0022, #999), solo `GET`:
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `GET /api/v1/chokepoints` | `gateway_chokepoints.v1` |
 * | `GET /api/v1/vessels` | `gateway_vessels.v1` (#1016) |
 */
import type { GatewayChokepoints, GatewayVessels } from '@/lib/chokepoints-contracts'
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

export async function fetchVessels(signal?: AbortSignal): Promise<GatewayVessels> {
  const res = await fetch('/api/v1/vessels', { signal, headers: { Accept: 'application/json' } })
  if (!res.ok) throw new Error(`el gateway respondió ${res.status}`)
  const body = (await res.json()) as Partial<GatewayVessels> | null
  if (!body || !Array.isArray(body.vessels) || typeof body.window_minutes !== 'number') {
    throw new Error('el gateway respondió algo que no es gateway_vessels.v1')
  }
  return body as GatewayVessels
}

/** Casi en vivo: se vuelve a pedir cada minuto. */
export const useVessels = () => useRemote('vessels', fetchVessels, REFRESH_MS)
