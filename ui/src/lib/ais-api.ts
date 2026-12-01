/**
 * Lectura del globo AIS desde el gateway (#1035), solo `GET`:
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `GET /api/v1/ais/vessels` | `gateway_ais_vessels.v1` |
 * | `GET /api/v1/ais/track?mmsi=…` | `gateway_ais_track.v1` |
 * | `GET /api/v1/ais/status` | `gateway_ais_status.v1` |
 * | `GET /api/v1/ais/dark-fleet` | `gateway_dark_fleet.v1` (#1120) |
 */
import type {
  GatewayAisStatus,
  GatewayAisTrack,
  GatewayAisVessels,
  GatewayDarkFleet,
} from '@/lib/ais-contracts'
import { REFRESH_MS, useRemote } from '@/lib/liquidity-api'

async function get(url: string, signal?: AbortSignal): Promise<unknown> {
  const res = await fetch(url, { signal, headers: { Accept: 'application/json' } })
  if (!res.ok) throw new Error(`el gateway respondió ${res.status}`)
  return res.json()
}

async function fetchAisVessels(signal?: AbortSignal): Promise<GatewayAisVessels> {
  const body = (await get('/api/v1/ais/vessels', signal)) as Partial<GatewayAisVessels> | null
  if (!body || !Array.isArray(body.vessels) || typeof body.window_minutes !== 'number') {
    throw new Error('el gateway respondió algo que no es gateway_ais_vessels.v1')
  }
  return body as GatewayAisVessels
}

async function fetchAisStatus(signal?: AbortSignal): Promise<GatewayAisStatus> {
  const body = (await get('/api/v1/ais/status', signal)) as Partial<GatewayAisStatus> | null
  if (!body || !body.feed || !Array.isArray(body.chokepoints) || !Array.isArray(body.ports)) {
    throw new Error('el gateway respondió algo que no es gateway_ais_status.v1')
  }
  return body as GatewayAisStatus
}

export async function fetchAisTrack(mmsi: string, signal?: AbortSignal): Promise<GatewayAisTrack> {
  if (!/^\d{9}$/.test(mmsi)) throw new Error('MMSI inválido')
  const body = (await get(`/api/v1/ais/track?mmsi=${mmsi}`, signal)) as Partial<GatewayAisTrack>
  if (!body || !Array.isArray(body.past) || !body.destination) {
    throw new Error('el gateway respondió algo que no es gateway_ais_track.v1')
  }
  return body as GatewayAisTrack
}

/** Casi en vivo: se vuelve a pedir cada minuto. */
export const useAisVessels = () => useRemote('ais-vessels', fetchAisVessels, REFRESH_MS)
export const useAisStatus = () => useRemote('ais-status', fetchAisStatus, REFRESH_MS)

export async function fetchDarkFleet(signal?: AbortSignal): Promise<GatewayDarkFleet> {
  const body = (await get('/api/v1/ais/dark-fleet', signal)) as Partial<GatewayDarkFleet> | null
  if (!body || !Array.isArray(body.gaps) || !body.definition) {
    throw new Error('el gateway respondió algo que no es gateway_dark_fleet.v1')
  }
  return body as GatewayDarkFleet
}

/** Huecos de AIS cerca de zonas de transbordo (#1120). */
export const useDarkFleet = () => useRemote('ais-dark-fleet', fetchDarkFleet, REFRESH_MS)
