/** Tipos de `gateway_tankers.v1` (#1049): respuesta de `GET /api/v1/tankers`. */
type Utc = string

export type LoadState = 'laden' | 'partly_laden' | 'ballast' | 'unknown'

/** Un buque tanque de la foto más nueva. La carga es una estimación por calado. */
export type TankerData = {
  mmsi: string
  imo: number | null
  name: string | null
  category: 'tanker_crude' | 'tanker_product' | 'tanker'
  lat: number
  lon: number
  zone_id: string
  position_at: Utc
  load_state: LoadState
  reason: string | null
  warning: string | null
  size_class: string | null
  load_fraction: number | null
  cargo_t: number | null
  barrels_low: number | null
  barrels_high: number | null
  basis: 'class' | 'history' | null
  stationary_since: Utc | null
  floating_storage: boolean
  sanction_list_at: Utc | null
  sanction_name: string | null
  sanction_programs: string | null
}

export type GatewayTankers = {
  as_of: Utc
  computed_at: Utc | null
  max_age_minutes: number
  source: string
  summary: {
    vessels: number
    laden: number
    partly_laden: number
    ballast: number
    unknown: number
    cargo_t: number
    floating_storage: number
    sanctioned: number
  }
  vessels: TankerData[]
}
