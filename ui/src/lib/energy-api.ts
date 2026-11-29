/**
 * Lectura de la energía semanal de la EIA desde el gateway (#882), solo `GET`:
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `GET /api/v1/energy` | `gateway_energy.v1`: las últimas semanas de cada serie |
 */
import type { GatewayEnergy } from '@/lib/energy-contracts'
import { REFRESH_MS, useRemote } from '@/lib/liquidity-api'

export async function fetchEnergy(signal?: AbortSignal): Promise<GatewayEnergy> {
  const res = await fetch('/api/v1/energy', { signal, headers: { Accept: 'application/json' } })
  if (!res.ok) throw new Error(`el gateway respondió ${res.status}`)
  return (await res.json()) as GatewayEnergy
}

export const useEnergy = () => useRemote('energy', fetchEnergy, REFRESH_MS)
