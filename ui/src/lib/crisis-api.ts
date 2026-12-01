/**
 * Exámenes de crisis desde el gateway (#1040):
 *
 * | Ruta | Contrato |
 * |---|---|
 * | `GET /api/v1/academy/crisis` | `crisis_exam_catalog.v1` |
 * | `POST /api/v1/academy/crisis` | `crisis_exam_view.v1#/$defs/open_request` → `crisis_exam_view.v1` |
 * | `POST /api/v1/academy/crisis/{id}/forecast` | `crisis_exam_view.v1#/$defs/forecast_request` → `crisis_exam_view.v1` |
 * | `POST /api/v1/academy/crisis/{id}/finish` | → `crisis_exam_result.v1` |
 *
 * El motor guarda el cursor y califica; la UI solo muestra y manda las probabilidades.
 */
import { postJson } from '@/lib/academy-api'
import { request } from '@/lib/paper-api'

const BASE = '/api/v1/academy/crisis'

export type Timeframe = '1h' | '1d'

export interface CrisisSeries {
  instrument_id: string
  timeframe: Timeframe
}

export interface CrisisEvent {
  id: string
  title: string
  summary: string
  show_from: string
  series: CrisisSeries[]
  checkpoints: number
  available: boolean
  reason: string | null
}

export interface CrisisSource {
  id: 'briefing' | 'calendar' | 'vix' | 'ust10y' | 'news' | 'gdelt' | 'chokepoints' | 'eia'
  name: string
  first_available_at: string | null
  note: string | null
}

export interface CrisisCatalog {
  version: number
  pass: { min_brier_skill: string; require_all_answered: boolean; provisional: boolean }
  events: CrisisEvent[]
  sources: CrisisSource[]
}

export interface CrisisBar {
  start: string
  end: string
  open: string
  high: string
  low: string
  close: string
}

export interface InfoItem {
  at: string
  source: 'briefing' | 'calendar' | 'vix' | 'ust10y'
  text: string
  value: string | null
}

export interface Bucket {
  lower_pct: string | null
  upper_pct: string | null
}

export interface CrisisQuestion {
  id: string
  instrument_id: string
  timeframe: Timeframe
  horizon_bars: number
  base_close: string
  buckets: Bucket[]
}

export interface CrisisView {
  session_id: string
  event_id: string
  title: string
  checkpoint_index: number
  checkpoints: number
  at: string
  finished: boolean
  series: (CrisisSeries & { bars: CrisisBar[] })[]
  info: InfoItem[]
  questions: CrisisQuestion[]
}

export interface ForecastRequest {
  checkpoint_index: number
  forecasts: { question_id: string; probabilities_pct: number[] }[]
}

export interface GradedQuestion {
  id: string
  checkpoint_index: number
  instrument_id: string
  timeframe: Timeframe
  horizon_bars: number
  base_close: string
  outcome_close: string
  outcome_end: string
  move_pct: string
  realized_bucket: number
  probabilities_pct: number[] | null
  brier: string | null
  brier_uniform: string
  log_score: string | null
  log_score_uniform: string
}

export interface CrisisResult {
  session_id: string
  event_id: string
  version: number
  passed: boolean
  provisional: boolean
  answered: number
  questions: GradedQuestion[]
  mean_brier: string | null
  mean_brier_uniform: string | null
  brier_skill: string | null
  mean_log_score: string | null
  mean_log_score_uniform: string | null
  graded_at: string
}

export const fetchCrisisCatalog = (signal?: AbortSignal) => request<CrisisCatalog>(BASE, { signal })
export const openCrisis = (eventId: string) => postJson<CrisisView>(BASE, { event_id: eventId })
export const sendForecast = (sessionId: string, body: ForecastRequest) =>
  postJson<CrisisView>(`${BASE}/${encodeURIComponent(sessionId)}/forecast`, body)
export const finishCrisis = (sessionId: string) =>
  postJson<CrisisResult>(`${BASE}/${encodeURIComponent(sessionId)}/finish`, {})

/** Texto de un tramo: «< −2 %», «−2 % a −0,5 %», «≥ 2 %». */
export function bucketLabel(b: Bucket): string {
  const pct = (s: string) => `${s.replace('-', '−').replace('.', ',')} %`
  if (b.lower_pct === null && b.upper_pct !== null) return `< ${pct(b.upper_pct)}`
  if (b.upper_pct === null && b.lower_pct !== null) return `≥ ${pct(b.lower_pct)}`
  if (b.lower_pct !== null && b.upper_pct !== null)
    return `${pct(b.lower_pct)} a ${pct(b.upper_pct)}`
  return 'cualquiera'
}

/** Reparto parejo en % enteros que suma 100 (el resto va a los primeros tramos). */
export function evenSplit(n: number): number[] {
  const base = Math.floor(100 / n)
  return Array.from({ length: n }, (_, i) => base + (i < 100 - base * n ? 1 : 0))
}
