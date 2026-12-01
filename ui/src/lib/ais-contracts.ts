/**
 * Tipos del globo AIS (#1035). Siguen **exactamente** `contracts/gateway_ais_vessels.v1`,
 * `gateway_ais_track.v1` y `gateway_ais_status.v1`. La UI no calcula nada: la categoría, el estado
 * de los pasos, el puerto inferido y la ruta estimada vienen del motor.
 */

type Utc = string

export const CATEGORIES = [
  'tanker_crude',
  'tanker_product',
  'tanker',
  'gas_lng',
  'gas_lpg',
  'container_ulcv',
  'container',
  'bulk',
  'general_cargo',
  'cargo',
  'other',
] as const
export type Category = (typeof CATEGORIES)[number]
export type Confidence = 'alta' | 'media' | 'baja'

export type AisVessel = {
  mmsi: string
  imo: number | null
  name: string | null
  ship_type: number
  category: Category | null
  confidence: Confidence | null
  category_basis: string | null
  length_m: number | null
  beam_m: number | null
  draught: number | null
  destination: string | null
  eta: Utc | null
  zone_id: string
  chokepoint_id: string | null
  lat: number
  lon: number
  sog: number | null
  cog: number | null
  heading: number | null
  nav_status: number | null
  available_at: Utc
  static_at: Utc | null
}

/** `gateway_ais_vessels.v1`: respuesta de `GET /api/v1/ais/vessels`. */
export type GatewayAisVessels = {
  as_of: Utc
  window_minutes: number
  source: 'AISStream.io'
  vessels: AisVessel[]
}

export type PortRef = { id: string; name: string; lat: number; lon: number }

/** `gateway_ais_track.v1`: respuesta de `GET /api/v1/ais/track?mmsi=…`. */
export type GatewayAisTrack = {
  as_of: Utc
  mmsi: string
  track_hours: number
  source: 'AISStream.io'
  past: { lat: number; lon: number; sog: number | null; available_at: Utc }[]
  origin: { port: PortRef; seen_at: Utc; basis: string } | null
  destination: {
    declared: string | null
    eta: Utc | null
    port: PortRef | null
    matched_by: 'locode' | 'nombre' | null
  }
  predicted: {
    basis: string
    points: [number, number][]
    distance_nm: number
    hours_at_current_sog: number | null
  } | null
}

export type ChokepointState = 'normal' | 'reducido' | 'casi_cerrado' | 'sin_datos'

export type ChokepointAisStatus = {
  computed_at: Utc
  window_hours: number
  n_recent: number
  baseline_windows: number
  baseline_median: number | null
  baseline_min: number | null
  baseline_max: number | null
  share_as_low: number | null
  ratio: number | null
  coverage: number
  state: ChokepointState
  reason: string | null
}

export type PortKind = 'crude' | 'product' | 'lng' | 'lpg' | 'container' | 'bulk'

export type AisPort = {
  id: string
  name: string
  locode: string
  lat: number
  lon: number
  kinds: PortKind[]
  approx: boolean
  source: string
}

/** `gateway_ais_status.v1`: respuesta de `GET /api/v1/ais/status`. */
export type GatewayAisStatus = {
  as_of: Utc
  source: 'AISStream.io'
  feed: {
    last_message_at: Utc | null
    down_since: Utc | null
    last_computed_at: Utc | null
    service_running: boolean
  }
  chokepoints: {
    chokepoint_id: string
    name: string
    lat: number
    lon: number
    status: ChokepointAisStatus | null
  }[]
  ports: AisPort[]
}

export type DarkFleetFix = { at: string; lat: number; lon: number }

export type DarkFleetGap = {
  mmsi: string
  imo: number | null
  name: string | null
  category: string
  box_id: string
  last_seen: DarkFleetFix
  reappeared: DarkFleetFix
  hours: number
  moved_km: number
  reappeared_inside: boolean
  coverage: number
  /** De la última foto de buques tanque (#1058); no se recalcula. */
  floating_storage: boolean
}

/** `gateway_dark_fleet.v1`: respuesta de `GET /api/v1/ais/dark-fleet` (#1120). */
export type GatewayDarkFleet = {
  as_of: string
  uncertainty: string
  source: string
  definition: {
    categories: string[]
    min_gap_hours: number
    lookback_days: number
    min_coverage: number
  }
  boxes: { id: string; name: string; bounds: [number, number, number, number] }[]
  gaps: DarkFleetGap[]
}
