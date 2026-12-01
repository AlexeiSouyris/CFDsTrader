/**
 * Lectura de los pasos estrechos de energía desde el gateway (ADR 0022, #999), solo `GET`:
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `GET /api/v1/chokepoints` | `gateway_chokepoints.v1` |
 * | `GET /api/v1/chokepoints/presence` | `gateway_chokepoint_presence.v1` (#1107) |
 * | `GET /api/v1/chokepoints/tension` | `gateway_chokepoint_tension.v1` (#1119) |
 *
 * Los buques salen de `lib/ais-api.ts` (#1035).
 */
import type {
  GatewayChokepointPresence,
  GatewayChokepoints,
  GatewayChokepointTension,
} from '@/lib/chokepoints-contracts'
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

export async function fetchPresence(signal?: AbortSignal): Promise<GatewayChokepointPresence> {
  const res = await fetch('/api/v1/chokepoints/presence', {
    signal,
    headers: { Accept: 'application/json' },
  })
  if (!res.ok) throw new Error(`el gateway respondió ${res.status}`)
  const body = (await res.json()) as Partial<GatewayChokepointPresence> | null
  if (!body || !Array.isArray(body.chokepoints) || !body.source) {
    throw new Error('el gateway respondió algo que no es gateway_chokepoint_presence.v1')
  }
  return body as GatewayChokepointPresence
}

/** Presencia de Global Fishing Watch; solo se pide con la capa prendida. */
export const usePresence = (on: boolean) =>
  useRemote(on ? 'chokepoints-presence' : null, fetchPresence, REFRESH_MS)

export async function fetchTension(signal?: AbortSignal): Promise<GatewayChokepointTension> {
  const res = await fetch('/api/v1/chokepoints/tension', {
    signal,
    headers: { Accept: 'application/json' },
  })
  if (!res.ok) throw new Error(`el gateway respondió ${res.status}`)
  const body = (await res.json()) as Partial<GatewayChokepointTension> | null
  if (!body || !Array.isArray(body.chokepoints) || !body.method) {
    throw new Error('el gateway respondió algo que no es gateway_chokepoint_tension.v1')
  }
  return body as GatewayChokepointTension
}

/** Índice de Tensión de Chokepoints (#1119), calculado por el motor. */
export const useTension = () => useRemote('chokepoints-tension', fetchTension, REFRESH_MS)
