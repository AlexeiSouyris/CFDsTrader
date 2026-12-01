/**
 * Grados-día de NOAA CPC contra su normal desde el gateway (#1131, ADR 0027), solo `GET`:
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `GET /api/v1/degree-days` | `gateway_degree_days.v1` |
 *
 * Tipos que siguen **exactamente** el contrato: valores como texto decimal, horas UTC. Las sumas
 * semanales y la diferencia contra la normal las calcula el motor; la UI solo las muestra.
 */
import { REFRESH_MS, useRemote } from '@/lib/liquidity-api'

export interface DegreeDaysWeek {
  week_end: string
  days_hdd: number
  days_cdd: number
  complete: boolean
  hdd: string
  hdd_normal: string
  hdd_vs_normal: string
  cdd: string
  cdd_normal: string
  cdd_vs_normal: string
}

export interface DegreeDaysDay {
  date: string
  hdd: string | null
  hdd_normal: string | null
  cdd: string | null
  cdd_normal: string | null
}

/** `gateway_degree_days.v1`: respuesta de `GET /api/v1/degree-days`. */
export interface GatewayDegreeDays {
  as_of: string
  region: string
  normals_period: string | null
  source: string
  note: string
  last_available_at: string | null
  weeks: DegreeDaysWeek[]
  days: DegreeDaysDay[]
}

export async function fetchDegreeDays(signal?: AbortSignal): Promise<GatewayDegreeDays> {
  const res = await fetch('/api/v1/degree-days', {
    signal,
    headers: { Accept: 'application/json' },
  })
  if (!res.ok) throw new Error(`el gateway respondió ${res.status}`)
  const body = (await res.json()) as Partial<GatewayDegreeDays> | null
  if (!body || !Array.isArray(body.weeks) || !Array.isArray(body.days)) {
    throw new Error('el gateway respondió algo que no es gateway_degree_days.v1')
  }
  return body as GatewayDegreeDays
}

export const useDegreeDays = () => useRemote('degree-days', fetchDegreeDays, REFRESH_MS)
