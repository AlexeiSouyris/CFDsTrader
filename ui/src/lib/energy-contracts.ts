/**
 * Tipos del panel de energía (#882). Siguen **exactamente** `contracts/gateway_energy.v1`:
 * valores de la EIA como texto decimal, horas UTC. `change` es un cálculo del motor (no un dato
 * de la EIA); la UI solo lo muestra.
 */

type Utc = string
type Decimal = string

export type EnergyUnit = 'thousand_barrels' | 'thousand_barrels_per_day' | 'percent' | 'bcf'

export type EnergyPoint = {
  period_end: string
  value: Decimal
  vintage: 'first' | 'revised'
  released_at: Utc | null
  retrieved_at: Utc
  change: Decimal | null
}

export type EnergySeries = {
  series_id: string
  title: string
  report: 'wpsr' | 'wngsr'
  unit: EnergyUnit
  points: EnergyPoint[]
}

/** `gateway_energy.v1`: respuesta de `GET /api/v1/energy`. */
export type GatewayEnergy = {
  as_of: Utc
  source: 'U.S. Energy Information Administration'
  series: EnergySeries[]
}
