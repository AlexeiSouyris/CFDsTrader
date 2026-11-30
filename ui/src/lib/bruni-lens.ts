/**
 * «Lente Bruni» (#968): tipos de `contracts/bruni_lens.v1` y lectura de
 * `GET /api/v1/bruni_lens`. **No calcula nada** (CLAUDE.md §1): cada condición y cada setup los
 * decide el motor con las reglas congeladas del programa 4. Acá solo están los nombres en
 * castellano de cada condición, en el orden del pre-registro.
 *
 * Educativa: no es una señal de operar, y esas reglas no pasaron nuestro método (lección 10.7).
 */
import { useEffect, useState } from 'react'

export type LensStatus = 'met' | 'not_met' | 'no_data' | 'not_applicable'
export type LensSide = 'long' | 'short'

export type LensProfile = { poc: string; vah: string; val: string }

export type ConditionsA = {
  two_candles: LensStatus
  both_valid: LensStatus
  body: LensStatus
  structure: LensStatus
  window: LensStatus
  warmup: LensStatus
}

export type ConditionsC = {
  window: LensStatus
  structure: LensStatus
  displacement: LensStatus
  value_area_return: LensStatus
  structure_intact: LensStatus
  close_beyond_previous: LensStatus
  close_beyond_value_area: LensStatus
  volume: LensStatus
  first_or_reentry: LensStatus
  strong_data: LensStatus
  room: LensStatus
  warmup: LensStatus
}

export type LensCSide = {
  conditions: ConditionsC
  setup: boolean
  extreme: string | null
  stop: string | null
}

export type LensCandle = {
  index: number
  /** inicio de la vela (UTC); no viene en el replay */
  start?: string
  structure: { current: LensSide | null; peripheral: LensSide | null }
  profile: { previous: LensProfile; developing: LensProfile } | null
  a: { side: LensSide | null; conditions: ConditionsA; setup: boolean; stop: string | null }
  c: { long: LensCSide; short: LensCSide }
}

export type LensRules = {
  body_points: string
  min_valid_in_zone: number
  target_r_a: string
  trigger_margin_points: string
  volume_sma: number
  value_area: string
  target_r_c: string
}

export type BruniLens = {
  instrument_id: string
  source: 'futures' | 'ibkr' | 'ig' | 'replay'
  timeframe: '15m'
  as_of?: string
  volume: boolean
  profile: boolean
  rules: LensRules
  candles: LensCandle[]
}

/** Instrumentos con la lente: donde se congelaron las reglas (`[bruni_lens]` del gateway). */
export const LENS_INSTRUMENTS = ['US100']

export async function fetchBruniLens(
  instrument: string,
  source: 'futures' | 'ibkr' | 'ig',
  signal?: AbortSignal,
): Promise<BruniLens> {
  const res = await fetch(
    `/api/v1/bruni_lens?instrument=${encodeURIComponent(instrument)}&source=${source}`,
    { signal, headers: { Accept: 'application/json' } },
  )
  if (!res.ok) throw new Error(`el gateway respondió ${res.status}`)
  return (await res.json()) as BruniLens
}

export const STATUS_TEXT: Record<LensStatus, string> = {
  met: 'sí',
  not_met: 'no',
  no_data: 'sin datos',
  not_applicable: 'todavía no aplica',
}

export const SIDE_TEXT: Record<LensSide, string> = { long: 'larga', short: 'corta' }

/** Estrategia A (H4.1), en el orden de la regla. `{body}` = cuerpo mínimo en puntos. */
export const A_LABELS: [keyof ConditionsA, string][] = [
  ['two_candles', 'Dos velas seguidas del mismo color'],
  ['both_valid', 'Las dos válidas (cuerpo mayor que la mecha más larga)'],
  ['body', 'Las dos con cuerpo ≥ {body} puntos'],
  ['structure', 'A favor de la estructura actual y la periférica'],
  ['window', 'Dentro del horario de entrada (sin roll ni dato fuerte)'],
  ['warmup', 'Datos suficientes (ATR)'],
]

/** Estrategia C (H4.3), en el orden del embudo del pre-registro. `{m}` = margen en puntos. */
export const C_LABELS: [keyof ConditionsC, string][] = [
  ['window', 'Dentro del horario de entrada'],
  ['structure', 'Estructura actual a favor'],
  ['displacement', 'Área de valor y POC de hoy más allá de los de ayer (tendencia)'],
  ['value_area_return', 'El precio volvió al área de valor de ayer'],
  ['structure_intact', 'El extremo de la estructura sigue sin perforar'],
  ['close_beyond_previous', 'Cierre más allá de la vela anterior + {m} puntos'],
  ['close_beyond_value_area', 'Cierre más allá del VAH (VAL en cortos) + {m} puntos'],
  ['volume', 'Volumen «eficiente» (menor que el anterior o que su media de {sma})'],
  ['first_or_reentry', 'Primera operación de la secuencia, o reentrada'],
  ['strong_data', 'Día sin dato fuerte (FOMC, IPC, empleo) ni roll'],
  ['room', 'Hay recorrido hasta el máximo (mínimo) de la estructura'],
  ['warmup', 'Datos suficientes (ATR)'],
]

/** El texto de una condición con los valores congelados que manda el motor. */
export function label(text: string, rules: LensRules): string {
  return text
    .replace('{body}', rules.body_points)
    .replace('{m}', rules.trigger_margin_points)
    .replace('{sma}', String(rules.volume_sma))
}

/** Cierre de una vela de 15 m (para ubicarla en el gráfico, que marca por cierre). */
export const closeOf = (start: string) =>
  new Date(Date.parse(start) + 15 * 60_000).toISOString().replace('.000Z', 'Z')

/**
 * Las velas donde el motor dice que se armó un setup completo, como marcas del gráfico (cierre
 * de la vela y lado). Para la A, el lado es el color del impulso.
 */
export function lensMarks(lens: BruniLens): { at: string; side: LensSide; label: string }[] {
  const out: { at: string; side: LensSide; label: string }[] = []
  for (const c of lens.candles) {
    if (!c.start) continue
    const at = closeOf(c.start)
    if (c.a.setup && c.a.side)
      out.push({ at, side: c.a.side, label: 'setup A de Bruni (educativo)' })
    for (const side of ['long', 'short'] as const)
      if (c.c[side].setup) out.push({ at, side, label: 'setup C de Bruni (educativo)' })
  }
  return out
}

export type LensState =
  | { status: 'off' }
  | { status: 'loading' }
  | { status: 'error'; message: string }
  | { status: 'ok'; data: BruniLens }

/**
 * Pide la lente mientras `instrument` no sea `null`, y otra vez cuando cambia `asOf` (la vista
 * trajo velas nuevas).
 */
export function useBruniLens(
  instrument: string | null,
  source: 'futures' | 'ibkr' | 'ig',
  asOf: string | null,
): LensState {
  // La última respuesta con lo que se pidió; mientras no llega la de este pedido, se sigue
  // mostrando la anterior del mismo instrumento y fuente (no parpadea cada minuto).
  const [got, setGot] = useState<{ key: string; state: LensState } | null>(null)
  const key = `${instrument}|${source}`
  useEffect(() => {
    if (!instrument) return
    const ctrl = new AbortController()
    fetchBruniLens(instrument, source, ctrl.signal)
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
