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

export type PresenceCell = { lat: number; lon: number; hours: number; vessels: number }

export type ChokepointPresence = {
  chokepoint_id: string
  name: string
  date: string | null
  available_at: Utc | null
  dataset: string | null
  hours_total: number
  cells: PresenceCell[]
}

/** `gateway_chokepoint_presence.v1`: respuesta de `GET /api/v1/chokepoints/presence` (#1107). */
export type GatewayChokepointPresence = {
  as_of: Utc
  source: {
    citation: 'Powered by Global Fishing Watch'
    url: 'https://globalfishingwatch.org'
    license: 'CC BY-NC 4.0'
    delay: 'atraso de 3 a 4 días'
  }
  cell_deg: number
  hours_max: number
  chokepoints: ChokepointPresence[]
}

/** Un componente del ITC; null si no tiene dato fresco o su línea base es chica. */
export type TensionComponent = {
  value: number
  baseline_mean: number
  baseline_sd: number
  n_baseline: number
  z: number
  contribution: number
  observed_at: Utc
} | null

export type ChokepointTension = {
  chokepoint_id: string
  name: string
  lon: number
  lat: number
  score: number | null
  /** Nombre de banda de config, o `sin_datos`. */
  band: string
  change_24h: number | null
  components: { transits: TensionComponent; ais: TensionComponent; conflict: TensionComponent }
  history: { at: Utc; score: number | null }[]
}

/** `gateway_chokepoint_tension.v1`: respuesta de `GET /api/v1/chokepoints/tension` (#1119). */
export type GatewayChokepointTension = {
  as_of: Utc
  uncertainty: string
  sources: {
    transits: 'International Monetary Fund, PortWatch, Daily Chokepoint Transit Calls and Trade Volume Estimates'
    ais: string
    conflict: 'The GDELT Project'
  }
  method: {
    weights: { transits: number; ais: number; conflict: number }
    z_full: number
    bands: { name: string; from: number }[]
  }
  chokepoints: ChokepointTension[]
}
