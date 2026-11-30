/**
 * Tipos de los pasos estrechos de energía (ADR 0022, #999). Siguen **exactamente**
 * `contracts/gateway_chokepoints.v1`: cifras de IMF PortWatch y conteos de GDELT tal cual, horas
 * UTC. La UI no calcula nada.
 */

type Utc = string

export type ChokepointDay = {
  date: string
  n_tanker: number
  n_total: number
  capacity_tanker: number
  available_at: Utc
}

export type ChokepointConflict = { computed_at: Utc; window_days: number; n_events: number }

export type ChokepointData = {
  chokepoint_id: string
  name: string
  lon: number
  lat: number
  days: ChokepointDay[]
  conflict: ChokepointConflict | null
}

/** `gateway_chokepoints.v1`: respuesta de `GET /api/v1/chokepoints`. */
export type GatewayChokepoints = {
  as_of: Utc
  sources: {
    transits: 'International Monetary Fund, PortWatch, Daily Chokepoint Transit Calls and Trade Volume Estimates'
    conflict: 'The GDELT Project'
  }
  chokepoints: ChokepointData[]
}

/** Un buque de `gateway_vessels.v1`: su última posición en la ventana, tal cual de AISStream. */
export type VesselData = {
  mmsi: string
  name: string | null
  ship_type: number
  chokepoint_id: string
  lat: number
  lon: number
  sog: number | null
  cog: number | null
  destination: string | null
  available_at: Utc
}

/** `gateway_vessels.v1`: respuesta de `GET /api/v1/vessels`. */
export type GatewayVessels = {
  as_of: Utc
  window_minutes: number
  source: 'AISStream.io'
  vessels: VesselData[]
}
