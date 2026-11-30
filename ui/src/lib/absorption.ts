/**
 * Absorción aproximada desde velas (#916, lección 11.4): tipos de `contracts/absorption.v1` y
 * lectura de `GET /api/v1/absorption`. **No calcula nada** (CLAUDE.md §1): qué vela es absorción,
 * en qué nivel y si después giró lo decide el motor (`cfds_liquidity::absorption`). Acá solo están
 * los textos en castellano.
 *
 * Provisoria y educativa: los umbrales no están aprobados por el dueño ni probados como ventaja;
 * no es una señal de operar.
 */
import { useEffect, useState } from 'react'

export type AbsorptionSource = 'futures' | 'ibkr' | 'ig'
export type AbsorptionSide = 'support' | 'resistance'
export type Confirmation = 'confirmed' | 'failed' | 'expired' | 'pending'

export type AbsorptionLevel = {
  origin: 'liquidity' | 'session' | 'pivot'
  kind: string
  price: string
}

export type AbsorptionEvent = {
  /** inicio de la vela (UTC) */
  start: string
  side: AbsorptionSide
  relative_volume: string
  range_atr: string
  high: string
  low: string
  close: string
  levels: AbsorptionLevel[]
  confirmation: Confirmation
  resolved_at: string | null
}

export type AbsorptionParams = {
  median_bars: number
  min_relative_volume: string
  max_range_atr: string
  atr_period: number
  touch_tolerance_atr: string
  confirm_bars: number
}

export type AbsorptionView = {
  instrument_id: string
  source: AbsorptionSource
  timeframe: '15m'
  as_of: string | null
  volume: boolean
  provisional: true
  params: AbsorptionParams
  events: AbsorptionEvent[]
}

export async function fetchAbsorption(
  instrument: string,
  source: AbsorptionSource,
  signal?: AbortSignal,
): Promise<AbsorptionView> {
  const res = await fetch(
    `/api/v1/absorption?instrument=${encodeURIComponent(instrument)}&source=${source}`,
    { signal, headers: { Accept: 'application/json' } },
  )
  if (!res.ok) throw new Error(`el gateway respondió ${res.status}`)
  return (await res.json()) as AbsorptionView
}

export const SIDE_TEXT: Record<AbsorptionSide, string> = {
  support: 'en soporte',
  resistance: 'en resistencia',
}

export const CONFIRMATION_TEXT: Record<Confirmation, string> = {
  confirmed: 'giró',
  failed: 'no aguantó',
  expired: 'sin giro',
  pending: 'pendiente',
}

const ORIGIN_TEXT: Record<AbsorptionLevel['origin'], string> = {
  liquidity: 'liquidez',
  session: 'sesión',
  pivot: 'pivotes',
}

/** Nombre corto de un nivel: su tipo en mayúsculas y de dónde sale (`PDL · liquidez`). */
export function levelText(l: AbsorptionLevel): string {
  const kind =
    l.origin === 'pivot'
      ? l.kind === 'support'
        ? 'soporte'
        : 'resistencia'
      : l.kind.replace(/_/g, ' ').toUpperCase()
  return `${kind} ${l.price} · ${ORIGIN_TEXT[l.origin]}`
}

/** Cierre de una vela de 15 m (el gráfico ubica las marcas por cierre). */
export const closeOf15m = (start: string) =>
  new Date(Date.parse(start) + 15 * 60_000).toISOString().replace('.000Z', 'Z')

/** Las absorciones como marcas del gráfico: cierre de la vela, lado y precio del extremo. */
export function absorptionMarks(
  view: AbsorptionView,
): { at: string; side: AbsorptionSide; price: string; label: string }[] {
  return view.events.map((e) => ({
    at: closeOf15m(e.start),
    side: e.side,
    price: e.side === 'support' ? e.low : e.high,
    label: `absorción ${SIDE_TEXT[e.side]} (vol. rel. ${e.relative_volume}, rango ${e.range_atr} ATR; ${CONFIRMATION_TEXT[e.confirmation]})`,
  }))
}

export type AbsorptionState =
  | { status: 'off' }
  | { status: 'loading' }
  | { status: 'error'; message: string }
  | { status: 'ok'; data: AbsorptionView }

/**
 * Pide la absorción mientras `instrument` no sea `null`, y otra vez cuando cambia `asOf` (la
 * vista trajo velas nuevas).
 */
export function useAbsorption(
  instrument: string | null,
  source: AbsorptionSource,
  asOf: string | null,
): AbsorptionState {
  const [got, setGot] = useState<{ key: string; state: AbsorptionState } | null>(null)
  const key = `${instrument}|${source}`
  useEffect(() => {
    if (!instrument) return
    const ctrl = new AbortController()
    fetchAbsorption(instrument, source, ctrl.signal)
      .then((data) => setGot({ key, state: { status: 'ok', data } }))
      .catch((e: unknown) => {
        if (!ctrl.signal.aborted)
          setGot({
            key,
            state: { status: 'error', message: e instanceof Error ? e.message : String(e) },
          })
      })
    return () => ctrl.abort()
  }, [instrument, source, asOf, key])
  if (!instrument) return { status: 'off' }
  return got?.key === key ? got.state : { status: 'loading' }
}
