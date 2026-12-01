/**
 * Niveles de GEX del SPX desde el gateway (#1086, ADR 0026, opción B: archivo manual), solo `GET`:
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `GET /api/v1/gex` | `gateway_gex.v1` |
 *
 * La UI no calcula nada: el gateway ya sumó la base estimada a cada nivel. Acá solo se elige qué
 * niveles van en el gráfico abierto (instrumento y fuente de velas).
 */
import { REFRESH_MS, useRemote } from '@/lib/liquidity-api'

export type GexRegime = 'positive' | 'negative' | 'neutral'

export interface GexStrike {
  strike: string
  call_gex: string
  put_gex: string
  net_gex: string
}

export interface GexSnapshot {
  source: string
  underlying: string
  retrieved_at: string
  spot: string
  spot_at: string
  contracts_used: number
  gamma_source: 'source' | 'black_scholes' | 'mixed'
  total_gex: string
  regime: GexRegime
  zero_gamma: string | null
  call_wall: string | null
  put_wall: string | null
  strikes: GexStrike[]
  top_levels: string[]
}

export interface GexMapped {
  target: string
  instrument_id: string
  candle_source: 'ig' | 'futures'
  basis: string
  candle_end: string
  zero_gamma: string | null
  call_wall: string | null
  put_wall: string | null
  top_levels: string[]
}

export interface GatewayGex {
  as_of: string
  max_age_hours: number
  assumption: string
  snapshot: GexSnapshot | null
  mapped: GexMapped[]
}

export async function fetchGex(signal?: AbortSignal): Promise<GatewayGex> {
  const res = await fetch('/api/v1/gex', { signal, headers: { Accept: 'application/json' } })
  if (!res.ok) throw new Error(`el gateway respondió ${res.status}`)
  const body = (await res.json()) as Partial<GatewayGex> | null
  if (!body || !Array.isArray(body.mapped) || typeof body.assumption !== 'string') {
    throw new Error('el gateway respondió algo que no es gateway_gex.v1')
  }
  return body as GatewayGex
}

/** `on = false` no pide nada. */
export const useGex = (on = true) => useRemote(on ? 'gex' : null, fetchGex, REFRESH_MS)

export type GexLineKind = 'zero_gamma' | 'call_wall' | 'put_wall' | 'level'

/** Una línea horizontal de solo mostrar en el gráfico de precio. */
export interface GexLine {
  price: string
  kind: GexLineKind
  label: string
}

export const LINE_NAME: Record<GexLineKind, string> = {
  zero_gamma: 'zero-gamma',
  call_wall: 'call wall',
  put_wall: 'put wall',
  level: 'nivel GEX',
}

/** Los niveles ya llevados al gráfico de `instrument` con velas de `source`, o `null`. */
export function gexMappedFor(
  data: GatewayGex,
  instrument: string,
  source: string,
): GexMapped | null {
  if (data.snapshot === null) return null
  const want = source === 'futures' || source === 'ibkr' ? 'futures' : 'ig'
  return data.mapped.find((m) => m.instrument_id === instrument && m.candle_source === want) ?? null
}

export function gexLines(m: GexMapped): GexLine[] {
  const named = new Set([m.zero_gamma, m.call_wall, m.put_wall])
  const lines: GexLine[] = []
  const add = (price: string | null, kind: GexLineKind) => {
    if (price !== null) lines.push({ price, kind, label: `${LINE_NAME[kind]} (${m.target})` })
  }
  add(m.zero_gamma, 'zero_gamma')
  add(m.call_wall, 'call_wall')
  add(m.put_wall, 'put_wall')
  for (const p of m.top_levels) if (!named.has(p)) add(p, 'level')
  return lines
}
